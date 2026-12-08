// Copyright (C) 2026 The Qt Company Ltd.
// SPDX-License-Identifier: LicenseRef-Qt-Commercial OR LGPL-3.0-only

#include "qmldebuggingenabler.h"

#include <QtQml/qqmldebug.h>

namespace rust::bridge::qmldebuggingenabler {

void enable_qml_debugging()
{
    QQmlDebuggingEnabler::enableDebugging(true);
}

} // namespace rust::bridge::qmldebuggingenabler
