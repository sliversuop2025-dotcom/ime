package local.xiaozhi.ime;

public final class Punct {
    private Punct() {
    }

    public static String chinese(char c) {
        switch (c) {
            case ',':
                return "，";
            case '.':
                return "。";
            case '?':
                return "？";
            case '!':
                return "！";
            case ';':
                return "；";
            case ':':
                return "：";
            case '(':
                return "（";
            case ')':
                return "）";
            case '\\':
                return "、";
            case '<':
                return "《";
            case '>':
                return "》";
            default:
                return null;
        }
    }
}
