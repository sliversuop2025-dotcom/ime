package local.xiaozhi.ime;

import org.apache.commons.lang3.StringUtils;

public final class EngineCandidate {
    public final String text;
    public final int units;
    public final String source;

    public EngineCandidate(String text, int units, String source) {
        this.text = StringUtils.defaultString(text);
        this.units = units;
        this.source = StringUtils.defaultString(source);
    }
}
