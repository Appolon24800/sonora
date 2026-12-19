# Rust looks up these classes and methods by name through JNI.
-keep,allowoptimization class app.sonora.host.ActivityBridge { *; }
-keep,allowoptimization class app.sonora.host.** { *; }
-keep,allowoptimization class app.sonora.host.KeystoreHost { *; }
-keep,allowoptimization class app.sonora.host.MediaHost { *; }
-keep,allowoptimization class app.sonora.host.SonoraActivity { public void gpui*(...); }
-keep,allowoptimization class dev.gpui.mobile.GpuiPathPicker { *; }
-keep,allowoptimization class org.rustls.platformverifier.** { *; }
