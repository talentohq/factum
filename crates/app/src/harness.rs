//! Bridge to the C++ harness (`cpp/harness.cpp`): offscreen screenshots with `grabWindow()`,
//! simulated keyboard input with QtTest, and the live-update test. These are the only things that
//! can't be done from Rust with cxx-qt-lib (it exposes neither QQuickWindow nor QTest).

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;

        include!("harness.h");
        #[namespace = "factum"]
        #[cxx_name = "hasRootWindow"]
        fn has_root_window(engine: &QQmlApplicationEngine) -> bool;
        /// `scenario`: "still" (one screenshot), "live" (cursor, external payment, second screenshot) or
        /// "script:FILE" (a JSON list of steps: keys, clicks, waits, screenshots, probes).
        #[namespace = "factum"]
        #[cxx_name = "installShots"]
        fn install_shots(engine: Pin<&mut QQmlApplicationEngine>, path_prefix: &QString, scenario: &QString);
    }
}
