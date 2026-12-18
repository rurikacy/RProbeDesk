package dev.rprobedesk

internal class CatalogEntry(val name: String, val label: String, val icon: ByteArray?)

/** The calling coroutine owns the ADB session and passes completed records to Rust. */
internal object NativeWorkspace {
    init { NativeCore.ensureLoaded() }

    @JvmStatic external fun apps(all: String, frozen: String, system: String, launcher: String?): Array<TargetApp>
    @JvmStatic external fun catalog(line: String): CatalogEntry?
    @JvmStatic external fun isIcon(bytes: ByteArray): Boolean
    @JvmStatic external fun manifest(bytes: ByteArray): ApkDetails
    @JvmStatic external fun action(user: Int, name: String, operation: String, activities: String?): String

    @JvmStatic external fun files(listing: String, encoded: Boolean): Array<TargetFile>
    @JvmStatic external fun path(directory: String, name: String): String
    @JvmStatic external fun regular(stamp: String): Boolean
    @JvmStatic external fun publish(source: String, destination: String, existing: String, sourceStamp: String?): String
}
