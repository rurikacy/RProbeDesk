package dev.rprobedesk

internal val panelCommand by lazy { NativeCore.panelCommand() }

internal data class PanelDetails(val overview: Map<String,String>, val sections: Map<String,Map<String,String>>)

internal fun parsePanelDetails(text: String): PanelDetails {
    val rows=NativeCore.panelDetails(text)
    val overview=linkedMapOf<String,String>()
    val sections=linkedMapOf<String,MutableMap<String,String>>()
    for (i in rows.indices step 3) {
        val group=rows[i]
        val fields=if(group.isEmpty()) overview else sections.getOrPut(group) { linkedMapOf() }
        fields[rows[i+1]]=rows[i+2]
    }
    return PanelDetails(overview,sections)
}
