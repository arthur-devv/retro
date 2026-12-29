#pragma once

#include <QQuickImageProvider>

// Line icons, as image://icons/<name>/<rrggbb>. Drawn here in the colour and
// size asked for, so they look the same whatever fonts are installed.
class Icons : public QQuickImageProvider {
public:
    Icons() : QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString& id, QSize* size, const QSize& requestedSize) override;
};
