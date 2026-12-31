//! 知意 Feather 模型的整句解码：组合编码器跑一次，解码器按 beam 逐 token 写出句子，
//! 每一步只允许写出与当前音节读音相符的字。可选地用同一个解码器当语言模型重排。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Result, anyhow};
use ort::session::Session;
use ort::value::Tensor;

use crate::prof;
use crate::segment::Unit;
use crate::vocab::{BOS, EOS, MASK, Vocab};

const COMP_CTX: usize = 160;
const LM_CTX: usize = 128;
const COMP_T: usize = 21;
const LM_WEIGHT: f32 = 0.5;
const LAYERS: usize = 4;
const HEADS: usize = 6;
const HEAD_DIM: usize = 64;
const SLOT_DIM: usize = 384;

pub struct Model {
    session: Session,
    pub vocab: Arc<Vocab>,
    pub(crate) lm: LmCache,
    /// 最近几次编码器的结果，最新的在后。逐键输入时上文常常没变，同一段读音也会用到两次。
    encoded: Vec<(EncodeKey, Arc<Memory>)>,
    /// 一段读音开头能写的 token。和上文无关，逐键输入时前面的音节反复用到。
    writable: HashMap<Vec<Unit>, Arc<Vec<usize>>>,
}

/// 编码器输出只由这些决定：上文，以及整句解码时的读音（语言模型模式没有读音）。
#[derive(PartialEq)]
struct EncodeKey {
    context: String,
    units: Option<Vec<Unit>>,
}

/// 保留几次编码结果。
const ENCODED: usize = 4;
/// 可写 token 表最多留几份，满了整个清掉。
const WRITABLE: usize = 256;

#[derive(Clone, Debug)]
pub struct Sentence {
    pub text: String,
    pub score: f32,
}

/// 一次解码用到的编码器输出。
pub(crate) struct Memory {
    cross_k: Vec<f32>,
    cross_v: Vec<f32>,
    cross_mask: Vec<bool>,
    t: usize,
    slots: Vec<f32>,
    slot_pos: Vec<usize>,
    last: usize,
}

#[derive(Clone)]
struct Beam {
    score: f32,
    tokens: Vec<i64>,
    chars: usize,
    row: usize,
}

/// 一个前缀之后的语言模型状态。
pub(crate) struct LmState {
    /// 下一个 token 的对数概率乘以 256，省一半内存。
    logp: Vec<i16>,
    k: Vec<f32>,
    v: Vec<f32>,
    len: usize,
}

impl LmState {
    pub(crate) fn logp(&self, id: usize) -> f32 {
        self.logp[id] as f32 / 256.0
    }
}

/// 只依赖上文和已写出的 token，和按键无关，逐键输入时大部分前缀可以直接复用。
#[derive(Default)]
pub(crate) struct LmCache {
    pub(crate) context: String,
    pub(crate) memory: Option<Arc<Memory>>,
    pub(crate) states: HashMap<Vec<i64>, LmState>,
}

/// 解码器的自注意力缓存，行序与产生它的 beam 一致。
pub(crate) struct Past {
    k: Vec<f32>,
    v: Vec<f32>,
    mask: Vec<bool>,
    len: usize,
    rows: usize,
}

pub type Cancel<'a> = Option<(&'a AtomicU64, u64)>;

fn ort_err<R>(e: ort::Error<R>) -> anyhow::Error {
    anyhow!("onnxruntime: {}", e.message())
}

fn tensor_f32(shape: Vec<usize>, data: Vec<f32>) -> Result<Tensor<f32>> {
    Tensor::from_array((shape, data)).map_err(ort_err)
}

fn tensor_i64(shape: Vec<usize>, data: Vec<i64>) -> Result<Tensor<i64>> {
    Tensor::from_array((shape, data)).map_err(ort_err)
}

fn tensor_bool(shape: Vec<usize>, data: Vec<bool>) -> Result<Tensor<bool>> {
    Tensor::from_array((shape, data)).map_err(ort_err)
}

fn scalar_bool(v: bool) -> Result<Tensor<bool>> {
    Tensor::from_array((Vec::<usize>::new(), vec![v])).map_err(ort_err)
}

fn cancelled(cancel: Cancel) -> bool {
    matches!(cancel, Some((flag, generation)) if flag.load(Ordering::Relaxed) != generation)
}

/// 能从 `units` 开头写起的 token，按编号从小到大。`force` 里某个位置有字时，这一位只能写这个字。
fn tokens_for(vocab: &Vocab, units: &[Unit], force: Option<&[Option<char>]>) -> Vec<usize> {
    let fits = |i: usize, c: u32| {
        if let Some(forced) = force.and_then(|f| f.get(i).copied().flatten())
            && vocab.char_index_of(forced) != Some(&c)
        {
            return false;
        }
        vocab.char_allows_idx(c, units[i].kind, &units[i].text)
    };
    let first: Vec<bool> = (0..vocab.char_count() as u32).map(|c| !units.is_empty() && fits(0, c)).collect();
    vocab
        .token_chars
        .iter()
        .enumerate()
        .filter(|(id, chars)| {
            *id as i64 != EOS
                && chars.len() <= units.len()
                && chars.first().is_some_and(|&c| first[c as usize])
                && chars.iter().enumerate().skip(1).all(|(i, &c)| fits(i, c))
        })
        .map(|(id, _)| id)
        .collect()
}

fn log_softmax(logits: &[f32]) -> Vec<f32> {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    // 比最大值低 30 以上的项加进去也改变不了单精度的和，不必算指数。
    let sum: f32 = logits.iter().map(|&x| x - max).filter(|&d| d > -30.0).map(f32::exp).sum();
    let log_sum = max + sum.ln();
    logits.iter().map(|&x| x - log_sum).collect()
}

/// 图在联想模式下把不会写出的 token 压低了 1e4，语言模型要算全部 token，先还原。
fn restore(logits: &mut [f32]) {
    for x in logits.iter_mut() {
        if *x < -5e3 {
            *x += 1e4;
        }
    }
}

fn log_add(a: f32, b: f32) -> f32 {
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    if lo <= -1e9 { hi } else { hi + (lo - hi).exp().ln_1p() }
}

impl Model {
    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        let vocab = Arc::new(Vocab::load(dir)?);
        // 进程里只能有一个 ONNX Runtime 环境，多次加载模型时共用。
        static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
        let env = ENV.get_or_init(|| ort::environment::init().build().expect("onnxruntime environment"));
        let session = Session::builder(env)
            .map_err(ort_err)?
            .with_intra_threads(threads)
            .map_err(ort_err)?
            .commit_from_file(dir.join("laya.feather.onnx"))
            .map_err(ort_err)?;
        Ok(Self { session, vocab, lm: LmCache::default(), encoded: Vec::new(), writable: HashMap::new() })
    }

    /// 整句候选，最好的在前。`rerank` 为真时再按语言模型得分重排。
    pub fn compose(
        &mut self,
        context: &str,
        units: &[Unit],
        beam: usize,
        k: usize,
        rerank: bool,
        cancel: Cancel,
    ) -> Result<Vec<Sentence>> {
        if units.is_empty() || units.len() > self.vocab.max_slots {
            return Ok(Vec::new());
        }
        self.compose_forced(context, units, beam, k, rerank, cancel, None)
    }

    /// 与 `compose` 相同。`force` 里某个位置有字时，这一位只能写出这个字。
    pub fn compose_forced(
        &mut self,
        context: &str,
        units: &[Unit],
        beam: usize,
        k: usize,
        rerank: bool,
        cancel: Cancel,
        force: Option<&[Option<char>]>,
    ) -> Result<Vec<Sentence>> {
        if units.is_empty() || units.len() > self.vocab.max_slots {
            return Ok(Vec::new());
        }
        let mem = self.encode(context, units)?;
        let mut done = self.search(&mem, units, beam, k, cancel, force)?;
        if cancelled(cancel) {
            return Ok(Vec::new());
        }
        if rerank && done.len() >= 2 {
            let texts: Vec<String> = done.iter().map(|s| s.text.clone()).collect();
            let lm = self.lm_score(context, &texts)?;
            for (s, l) in done.iter_mut().zip(lm) {
                s.score += LM_WEIGHT * l;
            }
            done.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        }
        done.truncate(k);
        Ok(done)
    }

    /// 开头的字词候选：只跑一步解码，列出能对上前几个音节的单字和词。
    pub fn first_tokens(&mut self, context: &str, units: &[Unit], limit: usize) -> Result<Vec<Sentence>> {
        if units.is_empty() || units.len() > self.vocab.max_slots {
            return Ok(Vec::new());
        }
        let mem = self.encode(context, units)?;
        let start = Beam { score: 0.0, tokens: vec![], chars: 0, row: 0 };
        let (logits, _) = self.step_comp(&mem, &[start], 0, None, units)?;
        let lp = log_softmax(&logits[0]);
        let mut order: Vec<usize> = self.writable(units, 0).iter().copied().filter(|&id| logits[0][id] > -5e3).collect();
        order.sort_by(|&a, &b| lp[b].partial_cmp(&lp[a]).unwrap_or(std::cmp::Ordering::Equal));
        let out = order
            .into_iter()
            .take(limit)
            .map(|id| Sentence { text: self.vocab.token_text[id].clone(), score: lp[id] })
            .collect();
        Ok(out)
    }

    /// 从第 `at` 个音节起能写的 token。
    fn writable(&mut self, units: &[Unit], at: usize) -> Arc<Vec<usize>> {
        let longest = self.vocab.token_chars.iter().map(Vec::len).max().unwrap_or(0);
        let window = &units[at..units.len().min(at + longest)];
        if let Some(found) = self.writable.get(window) {
            return found.clone();
        }
        if self.writable.len() >= WRITABLE {
            self.writable.clear();
        }
        let found = Arc::new(tokens_for(&self.vocab, window, None));
        self.writable.insert(window.to_vec(), found.clone());
        found
    }

    fn cached(&self, key: &EncodeKey) -> Option<Arc<Memory>> {
        self.encoded.iter().find(|(k, _)| k == key).map(|(_, memory)| memory.clone())
    }

    fn remember(&mut self, key: EncodeKey, memory: Memory) -> Arc<Memory> {
        if self.encoded.len() >= ENCODED {
            self.encoded.remove(0);
        }
        let memory = Arc::new(memory);
        self.encoded.push((key, memory.clone()));
        memory
    }

    fn encode(&mut self, context: &str, units: &[Unit]) -> Result<Arc<Memory>> {
        let key = EncodeKey { context: context.to_string(), units: Some(units.to_vec()) };
        if let Some(memory) = self.cached(&key) {
            return Ok(memory);
        }
        let v = &self.vocab;
        let mut ctx = v.encode(&(v.context_prefix.clone() + context));
        let head = v.encode(&v.context_prefix);
        if ctx.len() > COMP_CTX {
            let keep = COMP_CTX - head.len();
            let tail = ctx[ctx.len() - keep..].to_vec();
            ctx = head.into_iter().chain(tail).collect();
        }
        let mut ids = vec![BOS];
        ids.extend(ctx);
        ids.push(EOS);
        let mut uids = vec![0i64; ids.len()];
        let mut slot_pos = Vec::with_capacity(units.len());
        for u in units {
            slot_pos.push(ids.len());
            ids.push(MASK);
            uids.push(v.unit_id(u.kind, &u.text).unwrap_or(0) as i64);
        }
        let last = ids.len();
        ids.push(EOS);
        uids.push(0);
        let len = ids.len();
        let _span = prof::span(prof::ENCODE);
        let outputs = self
            .session
            .run(ort::inputs![
                "is_step" => scalar_bool(false)?,
                "is_compose" => scalar_bool(true)?,
                "input_ids" => tensor_i64(vec![1, len], ids)?,
                "unit_ids" => tensor_i64(vec![1, len], uids)?,
            ])
            .map_err(ort_err)?;
        let (ks, kd) = outputs["cross_k_out"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let (_, vd) = outputs["cross_v_out"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let (_, md) = outputs["cross_mask_out"].try_extract_tensor::<bool>().map_err(ort_err)?;
        let (_, sd) = outputs["slot_states"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let memory = Memory {
            cross_k: kd.to_vec(),
            cross_v: vd.to_vec(),
            cross_mask: md.to_vec(),
            t: ks[3] as usize,
            slots: sd.to_vec(),
            slot_pos,
            last,
        };
        drop(outputs);
        Ok(self.remember(key, memory))
    }

    /// 组合模式下解码一步：返回每个 beam 的 logits 和新的缓存。
    fn step_comp(
        &mut self,
        mem: &Memory,
        beams: &[Beam],
        pos: usize,
        past: Option<&Past>,
        units: &[Unit],
    ) -> Result<(Vec<Vec<f32>>, Past)> {
        let mut slot_x = Vec::with_capacity(beams.len() * SLOT_DIM);
        for b in beams {
            let p = if b.chars < units.len() { mem.slot_pos[b.chars] } else { mem.last };
            slot_x.extend_from_slice(&mem.slots[p * SLOT_DIM..(p + 1) * SLOT_DIM]);
        }
        self.step_raw(mem, beams, pos, past, true, Some(slot_x))
    }

    fn step_raw(
        &mut self,
        mem: &Memory,
        beams: &[Beam],
        pos: usize,
        past: Option<&Past>,
        comp: bool,
        slot_x: Option<Vec<f32>>,
    ) -> Result<(Vec<Vec<f32>>, Past)> {
        let n = beams.len();
        let (pk, pv, pm, plen) = match past {
            None => (
                vec![0f32; LAYERS * n * HEADS * HEAD_DIM],
                vec![0f32; LAYERS * n * HEADS * HEAD_DIM],
                vec![false; n],
                1,
            ),
            Some(p) => {
                // 只保留仍在 beam 里的行，顺序与 beams 一致。
                let len = p.len;
                let mut nk = vec![0f32; LAYERS * n * HEADS * len * HEAD_DIM];
                let mut nv = vec![0f32; nk.len()];
                let mut nm = vec![false; n * len];
                for l in 0..LAYERS {
                    for (j, b) in beams.iter().enumerate() {
                        for h in 0..HEADS {
                            let src = ((l * p.rows + b.row) * HEADS + h) * len * HEAD_DIM;
                            let dst = ((l * n + j) * HEADS + h) * len * HEAD_DIM;
                            nk[dst..dst + len * HEAD_DIM].copy_from_slice(&p.k[src..src + len * HEAD_DIM]);
                            nv[dst..dst + len * HEAD_DIM].copy_from_slice(&p.v[src..src + len * HEAD_DIM]);
                        }
                    }
                }
                for (j, b) in beams.iter().enumerate() {
                    nm[j * len..(j + 1) * len].copy_from_slice(&p.mask[b.row * len..(b.row + 1) * len]);
                }
                (nk, nv, nm, len)
            }
        };
        let per = HEADS * mem.t * HEAD_DIM;
        let mut ck = Vec::with_capacity(LAYERS * n * per);
        let mut cv = Vec::with_capacity(LAYERS * n * per);
        let mut cm = Vec::with_capacity(n * mem.t);
        for l in 0..LAYERS {
            for _ in 0..n {
                ck.extend_from_slice(&mem.cross_k[l * per..(l + 1) * per]);
                cv.extend_from_slice(&mem.cross_v[l * per..(l + 1) * per]);
            }
        }
        for _ in 0..n {
            cm.extend_from_slice(&mem.cross_mask[..mem.t]);
        }
        let prev: Vec<i64> = beams.iter().map(|b| b.tokens.last().copied().unwrap_or(0)).collect();
        let slot = slot_x.unwrap_or_else(|| vec![0f32; n * SLOT_DIM]);
        let _span = prof::span(prof::DECODE);
        let outputs = self
            .session
            .run(ort::inputs![
                "is_step" => scalar_bool(true)?,
                "dec_comp" => scalar_bool(comp)?,
                "slot_x" => tensor_f32(vec![n, SLOT_DIM], slot)?,
                "prev" => tensor_i64(vec![n], prev)?,
                "pos" => tensor_i64(vec![n], vec![pos as i64; n])?,
                "dec_past_k" => tensor_f32(vec![LAYERS, n, HEADS, plen, HEAD_DIM], pk)?,
                "dec_past_v" => tensor_f32(vec![LAYERS, n, HEADS, plen, HEAD_DIM], pv)?,
                "dec_past_mask" => tensor_bool(vec![n, plen], pm)?,
                "cross_k" => tensor_f32(vec![LAYERS, n, HEADS, mem.t, HEAD_DIM], ck)?,
                "cross_v" => tensor_f32(vec![LAYERS, n, HEADS, mem.t, HEAD_DIM], cv)?,
                "cross_mask" => tensor_bool(vec![n, mem.t], cm)?,
            ])
            .map_err(ort_err)?;
        let (ls, lg) = outputs["logits"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let vocab = *ls.last().unwrap_or(&0) as usize;
        let logits = (0..n).map(|j| lg[j * vocab..(j + 1) * vocab].to_vec()).collect();
        let (ps, kd) = outputs["present_0"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let (_, vd) = outputs["present_1"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let new_len = ps[3] as usize;
        let mut mask = Vec::with_capacity(n * new_len);
        for _ in 0..n {
            mask.extend(std::iter::repeat(true).take(new_len));
        }
        // 第一步的占位缓存长度为 1 且被 mask 掉，present 里已经把它换成了真实的第一列。
        let past = Past { k: kd.to_vec(), v: vd.to_vec(), mask, len: new_len, rows: n };
        Ok((logits, past))
    }

    /// 语言模型模式走一步，一批处理多条长度相同（都是 `pos` 个 token）的前缀。
    /// 每条给出上一步的状态（句首为 None）和它最后写出的 token。
    pub(crate) fn step_lm(&mut self, mem: &Memory, prefixes: &[(Option<&LmState>, i64)], pos: usize) -> Result<Vec<LmState>> {
        let n = prefixes.len();
        let beams: Vec<Beam> = prefixes
            .iter()
            .enumerate()
            .map(|(row, (_, last))| Beam { score: 0.0, tokens: vec![*last], chars: 0, row })
            .collect();
        let row_len = |len: usize| HEADS * len * HEAD_DIM;
        let past = prefixes.first().and_then(|(p, _)| p.as_ref()).map(|first| {
            let len = first.len;
            let mut k = Vec::with_capacity(LAYERS * n * row_len(len));
            let mut v = Vec::with_capacity(k.capacity());
            for l in 0..LAYERS {
                for (parent, _) in prefixes {
                    let parent = parent.expect("同一批前缀长度相同");
                    let at = l * row_len(len);
                    k.extend_from_slice(&parent.k[at..at + row_len(len)]);
                    v.extend_from_slice(&parent.v[at..at + row_len(len)]);
                }
            }
            Past { k, v, mask: vec![true; n * len], len, rows: n }
        });
        let (mut logits, past) = self.step_raw(mem, &beams, pos, past.as_ref(), false, None)?;
        let len = past.len;
        let out = logits
            .iter_mut()
            .enumerate()
            .map(|(j, row)| {
                restore(row);
                let logp = log_softmax(row).into_iter().map(|x| (x.max(-127.0) * 256.0) as i16).collect();
                let mut k = Vec::with_capacity(LAYERS * row_len(len));
                let mut v = Vec::with_capacity(LAYERS * row_len(len));
                for l in 0..LAYERS {
                    let at = (l * n + j) * row_len(len);
                    k.extend_from_slice(&past.k[at..at + row_len(len)]);
                    v.extend_from_slice(&past.v[at..at + row_len(len)]);
                }
                LmState { logp, k, v, len }
            })
            .collect();
        Ok(out)
    }

    fn search(
        &mut self,
        mem: &Memory,
        units: &[Unit],
        beam: usize,
        k: usize,
        cancel: Cancel,
        force: Option<&[Option<char>]>,
    ) -> Result<Vec<Sentence>> {
        let n = units.len();
        // 每个位置能写哪些 token 和束无关，用到时取一次。
        let mut allowed: Vec<Option<Arc<Vec<usize>>>> = vec![None; n + 1];
        let mut scored: Vec<(f32, usize)> = Vec::new();
        let mut beams = vec![Beam { score: 0.0, tokens: vec![], chars: 0, row: 0 }];
        let mut past: Option<Past> = None;
        let mut done: HashMap<String, f32> = HashMap::new();
        for pos in 0..COMP_T {
            if beams.is_empty() || cancelled(cancel) {
                break;
            }
            let (logits, new_past) = self.step_comp(mem, &beams, pos, past.as_ref(), units)?;
            past = Some(new_past);
            let mut next: Vec<Beam> = Vec::new();
            for (j, b) in beams.iter().enumerate() {
                let lp = log_softmax(&logits[j]);
                let left = n - b.chars;
                let ids = match &allowed[b.chars] {
                    Some(ids) => ids.clone(),
                    None => {
                        let ids = if left == 0 {
                            Arc::new(vec![EOS as usize])
                        } else if let Some(force) = force {
                            let force = force.get(b.chars..).unwrap_or_default();
                            Arc::new(tokens_for(&self.vocab, &units[b.chars..], Some(force)))
                        } else {
                            self.writable(units, b.chars)
                        };
                        allowed[b.chars] = Some(ids.clone());
                        ids
                    }
                };
                scored.clear();
                // 结束符只在写完全部音节时出现，它不看图里的屏蔽。
                scored.extend(ids.iter().filter(|&&id| left == 0 || logits[j][id] > -5e3).map(|&id| (lp[id], id)));
                scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
                for &(v, id) in scored.iter().take(beam) {
                    if v < -1e8 {
                        continue;
                    }
                    if id as i64 == EOS {
                        let text: String = b.tokens.iter().map(|&t| self.vocab.token_text[t as usize].as_str()).collect();
                        let entry = done.entry(text).or_insert(-1e9);
                        *entry = log_add(*entry, b.score + v);
                    } else if pos < COMP_T - 1 {
                        let mut tokens = b.tokens.clone();
                        tokens.push(id as i64);
                        next.push(Beam {
                            score: b.score + v,
                            tokens,
                            chars: b.chars + self.vocab.token_chars[id].len(),
                            row: j,
                        });
                    }
                }
            }
            next.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
            next.truncate(beam);
            beams = next;
            let mut best: Vec<f32> = done.values().copied().collect();
            best.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
            if best.len() >= k && (beams.is_empty() || beams[0].score < best[k - 1]) {
                break;
            }
        }
        let mut out: Vec<Sentence> = done.into_iter().map(|(text, score)| Sentence { text, score }).collect();
        out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        Ok(out)
    }

    /// 按上文联想接下来的词，概率高的在前。`english` 决定写英文还是中文。
    /// `prefix` 非空时只给以它开头的英文词（不分大小写），用来补全打了一半的单词。
    /// 每个词最多 `max_tokens` 个 token。
    pub fn next_words(&mut self, context: &str, english: bool, prefix: &str, k: usize, max_tokens: usize) -> Result<Vec<Sentence>> {
        let vocab = self.vocab.clone();
        let Some(rows) = vocab.next.as_ref() else { return Ok(Vec::new()) };
        if k == 0 {
            return Ok(Vec::new());
        }
        let context = if english { context.trim_end() } else { context };
        let prefix = prefix.to_lowercase();
        let mem = self.encode_lm(context)?;
        let texts = if english { &rows.text_en } else { &rows.text_zh };
        let first: &[usize] = if english { &rows.en_start } else { &rows.zh };
        let later: Vec<usize> = if english {
            rows.en_cont.iter().copied().chain([rows.end]).collect()
        } else {
            rows.zh.clone()
        };
        let max_tokens = max_tokens.min(rows.max_word_tokens);
        let mut beams = vec![Beam { score: 0.0, tokens: vec![], chars: 0, row: 0 }];
        let mut past: Option<Past> = None;
        let mut done: HashMap<String, f32> = HashMap::new();
        for pos in 0..=max_tokens {
            if beams.is_empty() {
                break;
            }
            let (logits, new_past) = self.step_raw(&mem, &beams, pos, past.as_ref(), false, None)?;
            past = Some(new_past);
            let allowed = if pos == 0 { first } else { &later };
            let mut next: Vec<Beam> = Vec::new();
            for (j, b) in beams.iter().enumerate() {
                let row = &logits[j];
                // 只在允许写的 token 里归一化。
                let picked: Vec<f32> = allowed.iter().map(|&id| row[id]).collect();
                let lp = log_softmax(&picked);
                let written: String = b.tokens.iter().map(|&t| texts[t as usize].as_str()).collect();
                let mut scored: Vec<(f32, usize)> = Vec::new();
                for (&id, &score) in allowed.iter().zip(&lp) {
                    if id == rows.end {
                        // 一个词至少一个 token；补全时还要写够打过的部分。
                        if pos > 0 && written.trim().to_lowercase().starts_with(&prefix) {
                            scored.push((score, id));
                        }
                        continue;
                    }
                    if pos == max_tokens {
                        continue;
                    }
                    if !prefix.is_empty() {
                        let word = format!("{written}{}", texts[id]).trim_start().to_lowercase();
                        if !word.starts_with(&prefix) && !prefix.starts_with(&word) {
                            continue;
                        }
                    }
                    scored.push((score, id));
                }
                scored.sort_by(|a, b| b.0.total_cmp(&a.0));
                for &(v, id) in scored.iter().take(k) {
                    if id == rows.end {
                        let word = written.trim().to_string();
                        if !word.is_empty() {
                            let entry = done.entry(word).or_insert(-1e9);
                            *entry = log_add(*entry, b.score + v);
                        }
                    } else {
                        let mut tokens = b.tokens.clone();
                        tokens.push(id as i64);
                        next.push(Beam { score: b.score + v, tokens, chars: 0, row: j });
                    }
                }
            }
            next.sort_by(|a, b| b.score.total_cmp(&a.score));
            next.truncate(k);
            beams = next;
            let mut best: Vec<f32> = done.values().copied().collect();
            best.sort_by(|a, b| b.total_cmp(a));
            if best.len() >= k && beams.first().is_none_or(|b| b.score < best[k - 1]) {
                break;
            }
        }
        let mut out: Vec<Sentence> = done.into_iter().map(|(text, score)| Sentence { text, score }).collect();
        out.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.text.cmp(&b.text)));
        out.truncate(k);
        Ok(out)
    }

    /// 语言模型模式下的编码器输出，只依赖上文。
    pub(crate) fn encode_lm(&mut self, context: &str) -> Result<Arc<Memory>> {
        let key = EncodeKey { context: context.to_string(), units: None };
        if let Some(memory) = self.cached(&key) {
            return Ok(memory);
        }
        let v = &self.vocab;
        let mut ids = vec![BOS];
        let ctx = v.encode(context);
        ids.extend(ctx.iter().rev().take(LM_CTX).rev());
        ids.push(EOS);
        let len = ids.len();
        let tail = [if len >= 3 { ids[len - 3] } else { -1 }, ids[len - 2]];
        let empty_enc = tensor_f32(vec![8, 1, 4, 0, 64], vec![])?;
        let empty_choice = tensor_f32(vec![1, 1, 4, 0, 64], vec![])?;
        let _span = prof::span(prof::ENCODE);
        let outputs = self
            .session
            .run(ort::inputs![
                "is_step" => scalar_bool(false)?,
                "input_ids" => tensor_i64(vec![1, len], ids.clone())?,
                "unit_ids" => tensor_i64(vec![1, len], vec![0i64; len])?,
                "past_enc_k" => empty_enc,
                "past_enc_v" => tensor_f32(vec![8, 1, 4, 0, 64], vec![])?,
                "past_choice_k" => empty_choice,
                "past_choice_v" => tensor_f32(vec![1, 1, 4, 0, 64], vec![])?,
                "past_mask" => tensor_bool(vec![1, 0], vec![])?,
                "marker_pos" => tensor_i64(vec![1, 1], vec![0])?,
                "ctx_tail" => tensor_i64(vec![1, 2], tail.to_vec())?,
            ])
            .map_err(ort_err)?;
        let (ks, kd) = outputs["cross_k_out"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let (_, vd) = outputs["cross_v_out"].try_extract_tensor::<f32>().map_err(ort_err)?;
        let (_, md) = outputs["cross_mask_out"].try_extract_tensor::<bool>().map_err(ort_err)?;
        let mem = Memory {
            cross_k: kd.to_vec(),
            cross_v: vd.to_vec(),
            cross_mask: md.to_vec(),
            t: ks[3] as usize,
            slots: Vec::new(),
            slot_pos: Vec::new(),
            last: 0,
        };
        drop(outputs);
        Ok(self.remember(key, mem))
    }

    /// 解码器当语言模型：给定上文，算每个句子的对数概率。
    pub(crate) fn lm_score(&mut self, context: &str, sentences: &[String]) -> Result<Vec<f32>> {
        let mem = self.encode_lm(context)?;
        let seqs: Vec<Vec<i64>> = sentences.iter().map(|s| self.vocab.encode_candidate(s)).collect();
        let steps = seqs.iter().map(|s| s.len()).max().unwrap_or(0);
        let n = seqs.len();
        let mut beams: Vec<Beam> = (0..n).map(|j| Beam { score: 0.0, tokens: vec![], chars: 0, row: j }).collect();
        let mut total = vec![0f32; n];
        let mut past: Option<Past> = None;
        for pos in 0..steps {
            let (mut logits, new_past) = self.step_raw(&mem, &beams, pos, past.as_ref(), false, None)?;
            past = Some(new_past);
            for (j, seq) in seqs.iter().enumerate() {
                if pos >= seq.len() {
                    continue;
                }
                restore(&mut logits[j]);
                let lp = log_softmax(&logits[j]);
                total[j] += lp[seq[pos] as usize];
                beams[j].tokens.push(seq[pos]);
            }
        }
        Ok(total)
    }
}
