package dev.trek.mobile.viz

import androidx.annotation.DrawableRes
import dev.trek.mobile.R
import dev.trek.mobile.ui.TrekSymbol

/** A drawing of the iPhone's symbol, and how much larger its box is than the symbol's point size. */
data class VizSymbol(@DrawableRes val drawable: Int, val factor: Float = 1.2f)

/** The icons the visualizations show, each by the iPhone's symbol in that place. */
object VizIcons {
    val BAR = VizSymbol(TrekSymbol.bars)
    /** A kind that isn't known, or isn't written yet. */
    val CHART = VizSymbol(TrekSymbol.chart)
    val LINE = VizSymbol(TrekSymbol.lines)
    val DONUT = VizSymbol(TrekSymbol.donut)
    val STATS = VizSymbol(TrekSymbol.stats)
    val TABLE = VizSymbol(TrekSymbol.table)
    val HEATMAP = VizSymbol(TrekSymbol.heatmap)
    val TREEMAP = VizSymbol(TrekSymbol.treemap)
    val TIMELINE = VizSymbol(TrekSymbol.timeline)
    val FLOW = VizSymbol(TrekSymbol.flow)
    val LAYERS = VizSymbol(TrekSymbol.layers)
    val MOCKUP = VizSymbol(TrekSymbol.mockup)
    val TEXT = VizSymbol(TrekSymbol.text)
    val MORE = VizSymbol(R.drawable.ic_ellipsis)
    val COPY = VizSymbol(R.drawable.ic_doc_on_doc, 1.26f)
    val JSON = VizSymbol(R.drawable.ic_curlybraces)
    val UP_RIGHT = VizSymbol(R.drawable.ic_arrow_up_right)
    val DOWN_RIGHT = VizSymbol(R.drawable.ic_arrow_down_right)
    val BACK = VizSymbol(R.drawable.ic_chevron_left)
    val FORWARD = VizSymbol(R.drawable.ic_chevron_right)
    val LOCK = VizSymbol(TrekSymbol.supervised)
    val SEARCH = VizSymbol(R.drawable.ic_magnifyingglass)
    val PHOTO = VizSymbol(R.drawable.ic_photo)
    val CELLULAR = VizSymbol(R.drawable.ic_cellularbars, 1.29f)
    val WIFI = VizSymbol(R.drawable.ic_wifi)
    val BATTERY = VizSymbol(R.drawable.ic_battery_100percent, 1.49f)

    fun kind(kind: String?): VizSymbol = when (kind) {
        "bar" -> BAR
        "line" -> LINE
        "donut" -> DONUT
        "stats" -> STATS
        "table" -> TABLE
        "heatmap" -> HEATMAP
        "treemap" -> TREEMAP
        "timeline" -> TIMELINE
        "flow" -> FLOW
        "layers" -> LAYERS
        "mockup" -> MOCKUP
        "text" -> TEXT
        else -> CHART
    }
}
