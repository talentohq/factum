#include "harness.h"

#include <QCoreApplication>
#include <QGuiApplication>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QJsonObject>
#include <QQuickItem>
#include <QQuickWindow>
#include <QWheelEvent>
// cc doesn't define QT_GUI_LIB the way qmake/CMake do; without it QTest lacks keyClick(QWindow*).
#ifndef QT_GUI_LIB
#define QT_GUI_LIB
#endif
#include <QTest>
#include <QTimer>
#include <cstdio>
#include <functional>

namespace factum {
namespace {
QQuickWindow *rootWindow(const QQmlApplicationEngine &engine) {
    const auto roots = engine.rootObjects();
    return roots.isEmpty() ? nullptr : qobject_cast<QQuickWindow *>(roots.first());
}

// Chained steps; each waits `ms` before running so QML gets to paint.
struct Steps : QObject {
    QList<QPair<int, std::function<void()>>> steps;
    void run(int i = 0) {
        if (i >= steps.size()) { QCoreApplication::quit(); return; }
        QTimer::singleShot(steps[i].first, this, [this, i] { steps[i].second(); run(i + 1); });
    }
};

QVariant prop(QQuickWindow *w, const char *name) { return w->property(name); }

bool shown(const QQuickItem *it) {
    for (; it; it = it->parentItem())
        if (!it->isVisible() || it->opacity() <= 0.01) return false;
    return true;
}

// The last visible item (painted on top) whose `text` is `text`, or whose objectName is `text`.
void findItem(QQuickItem *it, const QString &text, QQuickItem *&found) {
    if (!it) return;
    const QVariant t = it->property("text");
    if (shown(it) && it->width() > 0 && it->height() > 0 &&
        ((t.isValid() && t.toString().trimmed() == text) || it->objectName() == text))
        found = it;
    for (QQuickItem *c : it->childItems()) findItem(c, text, found);
}

// Where a step points: [x, y] in window coordinates, or the centre of an item found by its text.
bool target(QQuickWindow *w, const QJsonValue &v, QPoint &pt) {
    if (v.isArray()) { pt = QPoint(v.toArray().at(0).toInt(), v.toArray().at(1).toInt()); return true; }
    QQuickItem *found = nullptr;
    findItem(w->contentItem(), v.toString(), found);
    if (!found) { fprintf(stderr, "no item \"%s\"\n", qPrintable(v.toString())); return false; }
    pt = found->mapToScene(QPointF(found->width() / 2, found->height() / 2)).toPoint();
    return true;
}
}

bool hasRootWindow(const QQmlApplicationEngine &engine) { return rootWindow(engine) != nullptr; }

void installShots(QQmlApplicationEngine &engine, const QString &prefix, const QString &scenario) {
    QQuickWindow *w = rootWindow(engine);
    if (!w) return;
    auto *s = new Steps;
    s->setParent(w);
    auto shot = [w, prefix](const char *name) {
        const QString path = prefix + name;
        const bool ok = w->grabWindow().save(path);
        fprintf(stderr, "shot %s %s\n", ok ? "ok" : "FAIL", qPrintable(path));
    };
    if (scenario.startsWith("script:")) {
        // A JSON script: [{"keys": "Ctrl+N"}, {"type": "Fjord"}, {"click": "Issue…"}, {"click": [x, y]},
        // {"hover": …}, {"wheel": -3, "at": …}, {"size": [w, h]}, {"shot": "x.png"}, {"probe": "x"}, …].
        // Each step waits `wait` ms (250 by default) so QML gets to paint.
        QFile f(scenario.mid(7));
        if (!f.open(QIODevice::ReadOnly)) { fprintf(stderr, "no script %s\n", qPrintable(f.fileName())); QCoreApplication::exit(2); return; }
        const QJsonArray steps = QJsonDocument::fromJson(f.readAll()).array();
        s->steps << qMakePair(800, std::function<void()>([] {}));
        for (const auto &v : steps) {
            const QJsonObject o = v.toObject();
            const int wait = o.value("wait").toInt(250);
            s->steps << qMakePair(wait, std::function<void()>([=] {
                if (o.contains("keys"))
                    for (const QString &k : o.value("keys").toString().split(' ', Qt::SkipEmptyParts))
                        QTest::keySequence(w, QKeySequence::fromString(k));
                if (o.contains("type"))
                    for (const QChar ch : o.value("type").toString()) {
                        QKeyEvent press(QEvent::KeyPress, Qt::Key_unknown, Qt::NoModifier, QString(ch));
                        QKeyEvent release(QEvent::KeyRelease, Qt::Key_unknown, Qt::NoModifier, QString(ch));
                        QGuiApplication::sendEvent(w, &press);
                        QGuiApplication::sendEvent(w, &release);
                    }
                // The mouse, like a person: click, double click, hover, wheel; and the window size.
                QPoint pt;
                if (o.contains("click") && target(w, o.value("click"), pt))
                    QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier, pt);
                if (o.contains("dblclick") && target(w, o.value("dblclick"), pt))
                    QTest::mouseDClick(w, Qt::LeftButton, Qt::NoModifier, pt);
                if (o.contains("hover") && target(w, o.value("hover"), pt))
                    QTest::mouseMove(w, pt);
                if (o.contains("wheel") && target(w, o.value("at"), pt)) {
                    QWheelEvent e(pt, w->mapToGlobal(pt), QPoint(), QPoint(0, o.value("wheel").toInt() * 120),
                                  Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
                    QGuiApplication::sendEvent(w, &e);
                }
                if (o.contains("size")) {
                    const QJsonArray sz = o.value("size").toArray();
                    w->resize(sz.at(0).toInt(), sz.at(1).toInt());
                }
                if (o.contains("call")) {
                    QVariant ok;
                    QMetaObject::invokeMethod(w, qPrintable(o.value("call").toString()), Q_RETURN_ARG(QVariant, ok));
                }
                if (o.contains("probe")) {
                    QVariant r;
                    QMetaObject::invokeMethod(w, "probe", Q_RETURN_ARG(QVariant, r));
                    printf("PROBE %s %s\n", qPrintable(o.value("probe").toString()), qPrintable(r.toString()));
                    fflush(stdout);
                }
                if (o.contains("shot")) shot(qPrintable(o.value("shot").toString()));
            }));
        }
        s->run();
        return;
    }
    s->steps << qMakePair(800, std::function<void()>([=] { shot("01-invoices.png"); }));
    if (scenario == "live") {
        auto *before = new QJsonObject;
        // Move the cursor with the keyboard, like a person: four down = 2026-044, overdue.
        s->steps << qMakePair(200, std::function<void()>([=] {
            for (int i = 0; i < 4; ++i) QTest::keyClick(w, Qt::Key_Down);
        }));
        s->steps << qMakePair(300, std::function<void()>([=] {
            (*before)["row"] = prop(w, "currentRow").toInt();
            (*before)["ident"] = prop(w, "currentIdent").toString();
            (*before)["resets"] = prop(w, "resets").toInt();
            (*before)["updates"] = prop(w, "updates").toInt();
            // Another process records payment for the invoice in the current row.
            QVariant ok;
            QMetaObject::invokeMethod(w, "externalPayment", Q_RETURN_ARG(QVariant, ok));
            (*before)["payment_written"] = ok.toBool();
        }));
        // The watcher polls every 300 ms: give it plenty of time.
        s->steps << qMakePair(1500, std::function<void()>([=] {
            QJsonObject after;
            after["row"] = prop(w, "currentRow").toInt();
            after["ident"] = prop(w, "currentIdent").toString();
            after["status"] = prop(w, "currentStatus").toString();
            after["resets"] = prop(w, "resets").toInt();
            after["updates"] = prop(w, "updates").toInt();
            QJsonObject result{{"before", *before}, {"after", after}};
            printf("RESULT %s\n", QJsonDocument(result).toJson(QJsonDocument::Compact).constData());
            fflush(stdout);
            shot("02-after-payment.png");
            delete before;
        }));
    }
    s->run();
}
}
