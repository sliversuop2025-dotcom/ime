package local.xiaozhi.ime;

import org.apache.commons.collections4.CollectionUtils;
import org.apache.commons.lang3.StringUtils;
import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** 引擎返回的一次结果。 */
public final class EngineReply {
    public final boolean handled;
    public final String commit;
    public final String preedit;
    /** 全部候选，按序号选词。 */
    public final List<EngineCandidate> all;
    /** 九宫格时左栏可选的第一个音节。 */
    public final List<String> syllables;
    public final int highlight;
    public final boolean composing;
    /** 没有预编辑文字，all 是上屏后联想的词。 */
    public final boolean associating;
    /** 候选还没经过打分模型，定稿随后就到。 */
    public final boolean draft;

    private EngineReply(JSONObject obj) {
        handled = obj.optBoolean("handled", false);
        String text = obj.isNull("commit") ? null : obj.optString("commit", null);
        commit = StringUtils.isEmpty(text) ? null : text;
        preedit = obj.optString("preedit", "");
        all = candidates(obj.optJSONArray("all"));
        syllables = strings(obj.optJSONArray("syllables"));
        highlight = obj.optInt("highlight", 0);
        composing = obj.optBoolean("composing", false);
        associating = obj.optBoolean("associating", false);
        draft = obj.optBoolean("draft", false);
    }

    public boolean hasCommit() {
        return StringUtils.isNotEmpty(commit);
    }

    public boolean hasCandidates() {
        return CollectionUtils.isNotEmpty(all);
    }

    public static EngineReply parse(String json) {
        if (StringUtils.isBlank(json)) {
            return null;
        }
        try {
            return new EngineReply(new JSONObject(json));
        } catch (Exception ignored) {
            return null;
        }
    }

    private static List<EngineCandidate> candidates(JSONArray array) {
        if (array == null) {
            return Collections.emptyList();
        }
        List<EngineCandidate> list = new ArrayList<>(array.length());
        for (int i = 0; i < array.length(); i++) {
            JSONObject item = array.optJSONObject(i);
            if (item != null) {
                list.add(new EngineCandidate(
                        item.optString("text", ""),
                        item.optInt("units", 0),
                        item.optString("source", "")));
            }
        }
        return list;
    }

    private static List<String> strings(JSONArray array) {
        if (array == null) {
            return Collections.emptyList();
        }
        List<String> list = new ArrayList<>(array.length());
        for (int i = 0; i < array.length(); i++) {
            list.add(array.optString(i, ""));
        }
        return list;
    }
}
