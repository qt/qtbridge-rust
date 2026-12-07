// Copyright (C) 2025 The Qt Company Ltd.
// SPDX-License-Identifier: LicenseRef-Qt-Commercial OR LGPL-3.0-only

use qtbridge::{include_bytes_qml, QApp};

fn main() {

    // Images from https://rustacean.net/ by Karen Rustad Tölva.
    // Public domain.
    include_bytes_qml!("rustacean-orig-noshadow.png", prefix = "data");
    include_bytes_qml!("rustacean-flat-happy.png", prefix = "data");
    include_bytes_qml!("rustacean-orig-noshadow.png", prefix = "data2");
    include_bytes_qml!("text/example.txt", prefix = "data");
    include_bytes_qml!("example.txt", prefix = "text/data");

    QApp::new()
        .load_qml(include_bytes!("main.qml"))
        .run();
}
