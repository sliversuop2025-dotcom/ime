package local.xiaozhi.ime;

import android.content.Context;
import android.content.res.ColorStateList;

import com.mikepenz.iconics.IconicsDrawable;
import com.mikepenz.iconics.typeface.IIcon;
import com.mikepenz.iconics.typeface.library.googlematerial.GoogleMaterial;
import com.mikepenz.iconics.typeface.library.ionicons.Ionicons;

import org.apache.commons.lang3.Strings;

/**
 * 图标。名称前缀决定字库：gmd_ Material、ion_ 细线箭头。
 * Material 图标按字体自带的留白绘制，sizeDp 是整个 24 格图框的边长；
 * ion_ 图标铺满图框，sizeDp 就是图形长边。
 */
final class Icons {
    private Icons() {
    }

    static IconicsDrawable of(Context context, String name, int color, float sizeDp) {
        boolean thin = Strings.CS.startsWith(name, "ion_");
        IIcon icon;
        if (thin) {
            icon = Ionicons.INSTANCE.getIcon(name);
        } else {
            icon = GoogleMaterial.INSTANCE.getIcon(name);
        }
        IconicsDrawable drawable = new IconicsDrawable(context, icon);
        drawable.setColorList(ColorStateList.valueOf(color));
        drawable.setRespectFontBounds(!thin);
        int size = Math.round(sizeDp * context.getResources().getDisplayMetrics().density);
        drawable.setSizeXPx(size);
        drawable.setSizeYPx(size);
        return drawable;
    }
}
