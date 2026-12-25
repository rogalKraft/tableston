plugins {
    id("com.android.application") version "8.7.3" apply false
    id("org.jetbrains.kotlin.android") version "2.0.21" apply false
}

// Java does not find the test classes when their path has letters outside ASCII (Windows), so in
// such a folder the build output goes to %LOCALAPPDATA%\Tableston-build instead of build/.
val local: String? = System.getenv("LOCALAPPDATA")
if (local != null && rootDir.path.any { it.code > 127 }) {
    allprojects {
        layout.buildDirectory.set(File(local, "Tableston-build/${if (this == rootProject) "root" else name}"))
    }
}
