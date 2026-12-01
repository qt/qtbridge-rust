// Copyright (C) 2025 The Qt Company Ltd.
// SPDX-License-Identifier: LicenseRef-Qt-Commercial OR LGPL-3.0-only

use std::path::Path;

use qtbridge_build_utils::qt_build::{QtInstallation, get_cxx_qt_lib_include_path};

const FILES_BRIDGE: [&str; 10] = [
    "src/qabstract_item_model/proxy_cpp_bridge.rs",
    "src/qabstract_item_model/proxy_rust_bridge.rs",
    "src/qlist_model/proxy_cpp_bridge.rs",
    "src/qlist_model/proxy_rust_bridge.rs",
    "src/qobject/proxy_cpp_bridge.rs",
    "src/qobject/proxy_rust_bridge.rs",
    "src/qparser_status/proxy_cpp_bridge.rs",
    "src/qparser_status/proxy_rust_bridge.rs",
    "src/qtable_model/proxy_cpp_bridge.rs",
    "src/qtable_model/proxy_rust_bridge.rs",
];

const FILES_CPP: [&str; 5] = [
    "src/qabstract_item_model/cpp/QAbstractItemModelProxyCpp.cpp",
    "src/qlist_model/cpp/QListModelProxyCpp.cpp",
    "src/qobject/cpp/QObjectProxyCpp.cpp",
    "src/qparser_status/cpp/QParserStatusProxyCpp.cpp",
    "src/qtable_model/cpp/QTableModelProxyCpp.cpp",
];

// Headers without a .cpp next to them.
const FILES_H: [&str; 1] = [
    "src/cpp/qbaseproxy.h",
];

fn main() {

    let type_lib_include = std::env::var("DEP_QTBRIDGE_TYPE_LIB_INCLUDE")
    .expect("DEP_QTBRIDGE_TYPE_LIB_INCLUDE not set. This variable should have been set by qtbridge-type-lib");

    let runtime_include = std::env::var("DEP_QTBRIDGE_RUNTIME_INCLUDE")
    .expect("DEP_QTBRIDGE_RUNTIME_INCLUDE not set - This variable should have been set by qtbridge-runtime");

    let cxx_qt_include_dir = get_cxx_qt_lib_include_path()
        .expect("Failed to get cxx-qt-lib include dir");

    let qt = QtInstallation::default();
    let mut builder = cxx_build::bridges(FILES_BRIDGE);
    builder
        .std("c++17")
        .flag_if_supported("/Zc:__cplusplus")
        .flag_if_supported("/permissive-")
        .include("src")
        .include("../")
        .include(type_lib_include)
        .include(runtime_include)
        .include(cxx_qt_include_dir);
    qt.configure_builder(&mut builder);

    for cpp_file in FILES_CPP {
        builder.file(cpp_file);

        println!("cargo::rerun-if-changed={cpp_file}");
        let h_path = Path::new(cpp_file).with_extension("h");
        if h_path.is_file() {
            println!("cargo::rerun-if-changed={}", h_path.display());
        }
    }
    for h_file in FILES_H {
        println!("cargo::rerun-if-changed={h_file}");
    }

    let qt_modules = ["Core", "Gui", "Qml"];
    for include_dir in qt.include_dirs(qt_modules, true) {
        builder.include(include_dir);
    }

    builder.compile("qtbridge-interfaces");

    qt.link_modules(qt_modules);
}
