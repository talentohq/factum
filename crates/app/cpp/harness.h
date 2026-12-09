#pragma once
// Screenshot and test harness: drives the real QML offscreen (never touches the desktop).
#include <QQmlApplicationEngine>
#include <QString>

namespace factum {
bool hasRootWindow(const QQmlApplicationEngine &engine);
void installShots(QQmlApplicationEngine &engine, const QString &pathPrefix, const QString &scenario);
}
