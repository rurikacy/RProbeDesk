import org.jetbrains.compose.desktop.application.dsl.TargetFormat

plugins {
    kotlin("multiplatform")
    id("com.android.application")
    id("org.jetbrains.compose")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose.hot-reload")
}

val releaseVersion = "1.4.1"
// Compose 1.13 provides native MCP screenshots on desktop and requires AGP 9.1 on Android.
val sharedComposeVersion = "1.11.1"
val supportedAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86")
val developmentAbi = providers.gradleProperty("rprobeAbi").orNull?.also {
    require(it in supportedAbis) { "Unsupported rprobeAbi: $it" }
}

val catalogResources = tasks.register<Copy>("stageCatalog") {
    dependsOn(":catalog:assembleRelease")
    from(project(":catalog").layout.buildDirectory.file("outputs/apk/release/catalog-release-unsigned.apk"))
    rename { "rprobe-catalog.jar" }
    into(layout.buildDirectory.dir("generated/catalogResources"))
}

tasks.named("preBuild") { dependsOn(catalogResources) }

kotlin {
    jvmToolchain(17)
    androidTarget()
    jvm("desktop")
    sourceSets {
        commonMain.dependencies {
            implementation("org.jetbrains.compose.runtime:runtime:$sharedComposeVersion")
            implementation("org.jetbrains.compose.foundation:foundation:$sharedComposeVersion")
            implementation("org.jetbrains.compose.material:material:$sharedComposeVersion")
            implementation("org.jetbrains.compose.ui:ui:$sharedComposeVersion")
            implementation("org.jetbrains.compose.components:components-resources:$sharedComposeVersion")
            implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.10.2")
        }
        androidMain {
            kotlin.srcDir("src/shared/kotlin")
            kotlin.srcDir(layout.buildDirectory.dir("generated/tauri/${developmentAbi ?: supportedAbis.first()}"))
            dependencies {
                implementation("com.squareup.okhttp3:okhttp:4.12.0")
                implementation("androidx.activity:activity-compose:1.10.1")
                implementation("androidx.appcompat:appcompat:1.6.1")
                implementation("androidx.webkit:webkit:1.12.1")
                implementation("androidx.lifecycle:lifecycle-process:2.8.7")
                implementation("com.fasterxml.jackson.core:jackson-databind:2.18.4")
                implementation("com.fasterxml.jackson.datatype:jackson-datatype-json-org:2.18.4") {
                    exclude(group = "org.json", module = "json")
                }
                implementation("com.github.MuntashirAkon:libadb-android:3.1.1")
                implementation("org.conscrypt:conscrypt-android:2.5.3")
            }
        }
        named("desktopMain") {
            resources.srcDir(catalogResources)
            kotlin.srcDir("src/shared/kotlin")
            dependencies {
                implementation(compose.desktop.currentOs)
                implementation(compose.components.resources)
                implementation("com.squareup.okhttp3:okhttp:4.12.0")
                implementation("net.java.dev.jna:jna-platform:5.6.0")
                implementation("org.lwjgl:lwjgl-nfd:3.3.6")
                runtimeOnly("org.lwjgl:lwjgl:3.3.6:natives-windows")
                runtimeOnly("org.lwjgl:lwjgl-nfd:3.3.6:natives-windows")
                implementation("org.jetbrains.kotlinx:kotlinx-coroutines-swing:1.10.2")
            }
        }
        named("desktopTest") {
            dependencies {
                implementation(kotlin("test-junit"))
                implementation(compose.desktop.uiTestJUnit4)
                // Materialize the Compose UI constraint for Gradle's desktop test resolution.
                runtimeOnly("org.jetbrains.compose.ui:ui-backhandler:1.13.0-rc01")
            }
        }
        androidInstrumentedTest.dependencies {
            implementation("androidx.test:runner:1.6.2")
            implementation("androidx.test.ext:junit:1.2.1")
        }
    }
}

compose.resources {
    packageOfResClass = "dev.rprobedesk.resources"
    generateResClass = always
}

tasks.named<Test>("desktopTest") {
    val livePort = providers.environmentVariable("RPROBE_QA_PORT")
    val pairFile = providers.environmentVariable("RPROBE_QA_PAIR_FILE")
    inputs.property("testDevicePort", livePort.orElse(""))
    val target = providers.environmentVariable("RPROBE_QA_TARGET")
    inputs.property("liveTarget", target.orElse(""))
    val liveRun = target.isPresent || livePort.isPresent || pairFile.isPresent || providers.environmentVariable("RPROBE_QA_SWITCH_A").isPresent
    outputs.upToDateWhen { !liveRun }
    outputs.doNotCacheIf("Live device results belong to this run") { liveRun }
}

val stageTestFixture by tasks.registering(Copy::class) {
    dependsOn(":qa:fixture:assembleDebug")
    from(project(":qa:fixture").layout.buildDirectory.file("outputs/apk/debug/fixture-debug.apk"))
    into(layout.buildDirectory.dir("generated/qaAssets"))
}
tasks.matching { it.name in setOf("mergeDebugAndroidTestAssets", "generateDebugAndroidTestLintModel", "lintAnalyzeDebugAndroidTest") }
    .configureEach { dependsOn(stageTestFixture) }

android {
    namespace = "dev.rprobedesk"
    buildFeatures { buildConfig = true }
    compileSdk = 35
    defaultConfig {
        applicationId = "dev.rprobedesk"
        minSdk = 30
        targetSdk = 35
        versionCode = 29
        versionName = releaseVersion
        developmentAbi?.let { ndk.abiFilters.add(it) }
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    splits.abi {
        isEnable = developmentAbi == null && providers.gradleProperty("rprobeAbiApks").orNull == "true"
        reset()
        include(*supportedAbis.toTypedArray())
        isUniversalApk = true
    }
    buildTypes.getByName("release") {
        isMinifyEnabled = providers.gradleProperty("rprobeShrink").orNull != "false"
        isShrinkResources = isMinifyEnabled
        proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
    }
    sourceSets["main"].manifest.srcFile("src/androidMain/AndroidManifest.xml")
    sourceSets["main"].resources.srcDir(catalogResources)
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("generated/coreJniLibs"))
    sourceSets["main"].assets.srcDir("src/androidMain/assets")
    sourceSets["main"].res.srcDir("src/androidMain/res")
    sourceSets["androidTest"].assets.srcDir(layout.buildDirectory.dir("generated/qaAssets"))
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    if (System.getenv("RPROBE_KEYSTORE") != null) {
        val releaseKey = signingConfigs.create("distribution") {
            storeFile = file(System.getenv("RPROBE_KEYSTORE"))
            storePassword = System.getenv("RPROBE_STORE_PASSWORD")
            keyAlias = System.getenv("RPROBE_KEY_ALIAS") ?: "rprobedesk"
            keyPassword = System.getenv("RPROBE_KEY_PASSWORD") ?: storePassword
        }
        buildTypes.getByName("release").signingConfig = releaseKey
    }
}

compose.desktop.application {
    mainClass = "dev.rprobedesk.DesktopMainKt"
    jvmArgs += "-Drprobedesk.version=$releaseVersion"
    nativeDistributions {
        appResourcesRootDir.set(layout.buildDirectory.dir("generated/desktopResources"))
        targetFormats(TargetFormat.Msi)
        packageName = "RProbeDesk"
        packageVersion = releaseVersion
        vendor = "RProbeDesk"
        modules("jdk.unsupported","java.desktop", "jdk.crypto.ec", "java.management", "jdk.accessibility", "jdk.localedata")
        windows {
            iconFile.set(project.file("src/desktopMain/resources/rprobedesk.ico"))
            menu = true
            shortcut = true
            perUserInstall = true
            dirChooser = true
            upgradeUuid = "8ef5299a-7f60-4aae-9acb-bd7a1b9d1cc0"
        }
    }
}

tasks.withType<JavaExec>().matching { it.name in setOf("hotRunDesktop", "hotRunDesktopAsync") }.configureEach {
    dependsOn("prepareAppResources")
    systemProperty("compose.application.resources.dir", layout.buildDirectory.dir("generated/desktopResources/windows-x64").get().asFile)
    systemProperty("rprobedesk.version", releaseVersion)
}

tasks.withType<org.jetbrains.compose.desktop.application.tasks.AbstractJPackageTask>().matching {
    it.name == "packageMsi" || it.name == "packageReleaseMsi"
}.configureEach {
    val upgradeScript = project.file("packaging/windows/upgrade.ps1")
    inputs.file(upgradeScript)
    doLast {
        val msi = destinationDir.get().asFile.resolve("RProbeDesk-$releaseVersion.msi")
        project.exec {
            commandLine("powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", upgradeScript, msi)
        }
    }
}

apply(from = "native.gradle.kts")
