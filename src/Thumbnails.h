#pragma once

#include <QCache>
#include <QMutex>
#include <QQuickAsyncImageProvider>
#include <QThreadPool>
#include <atomic>

// Covers at the size they are drawn, as image://covers/<percent-encoded file URL>.
//
// With "poster:" in front of the URL the result is a finished 2:3 cover with
// rounded corners: art near that shape is trimmed to it, and any other art is
// shown whole over a blurred copy of itself. Doing it here leaves each cover
// a single texture, which is what keeps a large library scrolling smoothly.
//
// With "backdrop:" it is a small, heavily blurred wide picture, to stretch
// behind a page.
//
// Qt decodes every Image on one thread and drops the pixels once nothing
// shows them, so a page of full-size scans took seconds to fill, each time.
// This decodes on every core and remembers the reduced result.
class Thumbnails : public QQuickAsyncImageProvider {
public:
    // Of a poster, as a share of its width. Kept in step with Theme.js.
    static constexpr double cornerRadius = 0.045;

    Thumbnails();
    ~Thumbnails() override;

    QQuickImageResponse* requestImageResponse(const QString& id, const QSize& requestedSize) override;

    // Thread-safe. Null for anything that is not a readable local image.
    QImage load(const QString& id, const QSize& requestedSize);
    bool stopping() const { return m_stopping; }

private:
    QThreadPool m_pool;
    QMutex m_mutex;
    QCache<QString, QImage> m_cache;   // cost in KiB
    std::atomic_bool m_stopping = false;
};
