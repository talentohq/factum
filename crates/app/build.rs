// Cargo-only build: cxx-qt-build generates the C++ QObjects, runs moc, embeds the QML as a
// resource (qrc), compiles the C++ harness and links Qt. No CMake or qmake.
use cxx_qt_build::{CppFile, CxxQtBuilder, QmlModule};

fn main() {
    let mut files: Vec<String> = std::fs::read_dir("qml")
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "qml") || p.file_name().is_some_and(|n| n == "qmldir"))
        .map(|p| p.display().to_string())
        .collect();
    files.sort();
    // The QML ships as a resource (qrc:/qml/...), outside the Rust type module, so during
    // development the same QML can be loaded from disk (--qml-dir) without rebuilding.
    let mut qrc = String::from("<RCC><qresource prefix=\"/\">\n");
    for f in &files {
        qrc.push_str(&format!(
            "<file alias=\"{f}\">{}/{f}</file>\n",
            env!("CARGO_MANIFEST_DIR")
        ));
        println!("cargo::rerun-if-changed={f}");
    }
    qrc.push_str("</qresource></RCC>\n");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("factum.qrc");
    // Only if it changed: rewriting it every time would force a rebuild of all generated C++.
    if std::fs::read_to_string(&out).ok().as_deref() != Some(qrc.as_str()) {
        std::fs::write(&out, qrc).unwrap();
    }
    println!("cargo::rerun-if-changed=qml");
    println!("cargo::rerun-if-changed=../../share/app/i18n");

    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("Factum"))
        .qt_module("Gui")
        .qt_module("Quick")
        .qt_module("QuickControls2")
        .qt_module("Test")
        .files(["src/palette.rs", "src/invoices.rs", "src/core.rs", "src/harness.rs"])
        .qrc(&out)
        .cpp_files([CppFile::from("cpp/harness.h"), CppFile::from("cpp/harness.cpp")]);
    // SAFETY: only adds the C++ harness include path.
    let builder = unsafe {
        builder.cc_builder(|cc| {
            cc.include("cpp");
        })
    };
    builder.build();
}
