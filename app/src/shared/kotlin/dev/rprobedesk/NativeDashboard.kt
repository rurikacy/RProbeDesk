package dev.rprobedesk

internal object NativeDashboard {
    init { NativeCore.ensureLoaded() }

    @JvmStatic external fun delayMillis(focused:Boolean, elapsed:Long):Long
    @JvmStatic external fun append(previous:DoubleArray, captured:Long, value:Double):DoubleArray
}

/** Each native snapshot owns its bounds and normalized animation coordinates. */
internal class MetricTrend(private val data:DoubleArray = doubleArrayOf(Double.NaN,Double.NaN)) {
    val size get() = (data.size-2)/6
    val minimum get() = data[0].takeIf(Double::isFinite)
    val maximum get() = data[1].takeIf(Double::isFinite)
    fun append(at:Long,value:Double?) = MetricTrend(NativeDashboard.append(data,at,value ?: Double.NaN))
    fun x(index:Int,fraction:Float) = interpolate(4+6*index,fraction)
    fun y(index:Int,fraction:Float) = interpolate(5+6*index,fraction)
    private fun interpolate(offset:Int,fraction:Float):Float {
        val from=data[offset+2]
        return (from+(data[offset]-from)*fraction).toFloat()
    }
}

internal class DashboardHistory(
    val cpu:MetricTrend=MetricTrend(), val load:MetricTrend=MetricTrend(),
    val gpu:MetricTrend=MetricTrend(), val memory:MetricTrend=MetricTrend()
) {
    fun append(at:Long,sample:DeskMetrics?) = DashboardHistory(
        cpu.append(at,sample?.cpu), load.append(at,sample?.load),
        gpu.append(at,sample?.gpu), memory.append(at,sample?.memoryPercent)
    )
}
