// Copyright (C) 2026 The Qt Company Ltd.
// SPDX-License-Identifier: LicenseRef-Qt-Commercial OR LGPL-3.0-only

//! Debug builds started with `-qmljsdebugger` accept QML tooling such as
//! the QML debugger, the QML profiler and `qmlpreview`.

#[cxx::bridge]
mod ffi {
    #[namespace = "rust::bridge::qmldebuggingenabler"]
    unsafe extern "C++" {
        include!("cpp/qmldebuggingenabler.h");

        fn enable_qml_debugging();
    }
}

/// Must run before the QGuiApplication is created.
pub(crate) fn enable_debugging_if_requested() {
    // QML tools pass -qmljsdebugger to the process they start.
    let requested = std::env::args_os().skip(1).any(|arg| {
        let arg = arg.to_string_lossy();
        let name = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-'));
        name.is_some_and(|n| n == "qmljsdebugger" || n.starts_with("qmljsdebugger="))
    });
    if cfg!(debug_assertions) && requested {
        ffi::enable_qml_debugging();
    }
}
