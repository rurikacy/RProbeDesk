package dev.rprobedesk

internal data class DeskProbe(val facts:Map<String,String>, val digest:String?) {
    val model get() = facts.getValue("型号")
    fun review(device: DeskDevice, checkIdentifiers:Boolean):String? {
        val reason = NativeCore.review(
            device.verifiedEndpoint!=null && device.verifiedEndpoint!=device.address, checkIdentifiers,
            device.lastUsed>0, device.deviceDigest.orEmpty(), digest.orEmpty(), device.lastModel.orEmpty(), model
        ) ?: return null
        return buildString {
            appendLine(reason)
            appendLine("${device.label} · ${device.address}")
            device.lastModel?.let { appendLine("上次型号  $it") }
            appendLine("当前型号  $model")
            append("Android ${facts["Android"]} · 用户 ${facts["Android 用户"]}")
        }
    }
}

internal fun probeCommand(checkIdentifiers:Boolean):String {
    val fields=listOf("model" to "ro.product.model","release" to "ro.build.version.release",
        "sdk" to "ro.build.version.sdk","abi" to "ro.product.cpu.abilist",
        "brand" to "ro.product.manufacturer","soc" to "ro.soc.model","board" to "ro.board.platform",
        "patch" to "ro.build.version.security_patch")
    return buildString {
        fields.forEach { (name,property) -> appendLine("printf '$name='; getprop $property") }
        appendLine("""wm size 2>/dev/null | awk '/size:/{v=${'$'}NF} END{print "size=" v}'""")
        appendLine("""wm density 2>/dev/null | awk '/density:/{v=${'$'}NF} END{print "density=" v}'""")
        appendLine("""ip -o link show up 2>/dev/null | awk '/link\/ether/{sub(":$", "", $2); for(i=1;i<NF;i++) if(${'$'}i=="link/ether") print "mac=" $2 "  " $(i+1)}'""")
        appendLine("printf 'user='; am get-current-user 2>/dev/null || cmd activity get-current-user 2>/dev/null")
        if(checkIdentifiers) {
            appendLine("printf 'serial='; getprop ro.serialno")
            appendLine("printf 'androidId='; settings --user current get secure android_id 2>/dev/null")
        }
    }
}

internal fun parseProbe(output:String):DeskProbe {
    val fields=NativeCore.probe(output)
    val facts=linkedMapOf<String,String>()
    for (i in 1 until fields.size step 2) facts[fields[i]]=fields[i+1]
    return DeskProbe(facts,fields[0].ifEmpty { null })
}
