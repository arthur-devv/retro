#include "Thumbnails.h"
#include "Artwork.h"

#include <QDateTime>
#include <QImageReader>
#include <QPainter>
#include <QPainterPath>
#include <QUrl>
#include <memory>

namespace {

// Decoding outlives a tile that scrolls away, so the job and the
// response share this flag rather than pointing at each other's state.
using Flag = std::shared_ptr<std::atomic_bool>;

class Response : public QQuickImageResponse {
    Q_OBJECT
public:
    Flag cancelled = std::make_shared<std::atomic_bool>(false);

    QQuickTextureFactory* textureFactory() const override
    {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }
    QString errorString() const override
    {
        return m_image.isNull() ? QStringLiteral("Could not read the cover") : QString();
    }
    void cancel() override { *cancelled = true; }

public slots:
    void finish(const QImage& image)
    {
        m_image = image;
        emit finished();
    }

private:
    QImage m_image;
};

class Job : public QObject, public QRunnable {
    Q_OBJECT
public:
    Job(Thumbnails* owner, const QString& id, const QSize& size, const Flag& cancelled)
        : m_owner(owner), m_id(id), m_size(size), m_cancelled(cancelled) {}

    void run() override
    {
        emit done(*m_cancelled || m_owner->stopping() ? QImage() : m_owner->load(m_id, m_size));
    }

signals:
    void done(const QImage& image);

private:
    Thumbnails* m_owner;
    QString m_id;
    QSize m_size;
    Flag m_cancelled;
};

// Three box blurs are close enough to a gaussian for a backdrop.
QImage blurred(QImage image, int radius)
{
    image.convertTo(QImage::Format_RGB32);
    QImage out(image.size(), QImage::Format_RGB32);
    for (int pass = 0; pass < 6; ++pass) {
        const bool rows = pass % 2 == 0;
        const int lines = rows ? image.height() : image.width();
        const int length = rows ? image.width() : image.height();
        const auto at = [rows](QImage& target, int line, int i) -> QRgb& {
            return reinterpret_cast<QRgb*>(target.scanLine(rows ? line : i))[rows ? i : line];
        };
        for (int line = 0; line < lines; ++line) {
            int r = 0, g = 0, b = 0;
            const auto add = [&](int i, int sign) {
                const QRgb c = at(image, line, qBound(0, i, length - 1));
                r += sign * qRed(c); g += sign * qGreen(c); b += sign * qBlue(c);
            };
            for (int i = -radius; i <= radius; ++i)
                add(i, 1);
            const int count = 2 * radius + 1;
            for (int i = 0; i < length; ++i) {
                at(out, line, i) = qRgb(r / count, g / count, b / count);
                add(i + radius + 1, 1);
                add(i - radius, -1);
            }
        }
        std::swap(image, out);
    }
    return image;
}

QImage filling(const QImage& art, const QSize& size)
{
    const QImage scaled = art.scaled(size, Qt::KeepAspectRatioByExpanding, Qt::SmoothTransformation);
    return scaled.copy((scaled.width() - size.width()) / 2, (scaled.height() - size.height()) / 2,
                       size.width(), size.height());
}

QImage poster(QImageReader& reader, const QSize& size)
{
    const QSize full = reader.size();
    const bool fits = Artwork::fitsPoster(full);
    // Decode no more than is drawn. The backdrop is made from the same pixels.
    const QSize wanted = full.scaled(size, fits ? Qt::KeepAspectRatioByExpanding : Qt::KeepAspectRatio);
    if (full.isValid() && wanted.width() < full.width())
        reader.setScaledSize(wanted.expandedTo({ 1, 1 }));
    const QImage art = reader.read();
    if (art.isNull())
        return {};

    QImage out(size, QImage::Format_ARGB32_Premultiplied);
    out.fill(Qt::transparent);
    QPainter painter(&out);
    painter.setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
    painter.setPen(Qt::NoPen);
    const double radius = size.width() * Thumbnails::cornerRadius;
    const auto paint = [&painter](const QImage& image, const QRectF& area, double corner) {
        QBrush brush(image);
        brush.setTransform(QTransform::fromTranslate(area.x(), area.y()));
        painter.setBrush(brush);
        painter.drawRoundedRect(area, corner, corner);
    };
    const QRectF whole(0, 0, size.width(), size.height());
    if (fits) {
        paint(filling(art, size), whole, radius);
        return out;
    }

    // Art with transparency gets the surface colour behind it.
    QImage solid(art.size(), QImage::Format_RGB32);
    solid.fill(QColor(0x1c, 0x1f, 0x24));
    QPainter(&solid).drawImage(0, 0, art);
    const QImage backdrop = blurred(filling(solid, { 60, 90 }), 5)
        .scaled(size, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
    paint(backdrop, whole, radius);
    QLinearGradient shade(0, 0, 0, size.height());
    shade.setColorAt(0, QColor(10, 11, 13, 70));
    shade.setColorAt(1, QColor(10, 11, 13, 150));
    painter.setBrush(shade);
    painter.drawRoundedRect(whole, radius, radius);

    const double margin = size.width() * 0.06;
    const QSize inner = art.size().scaled(QSize(int(size.width() - 2 * margin), int(size.height() - 2 * margin)),
                                          Qt::KeepAspectRatio).expandedTo({ 1, 1 });
    const QRectF area(QPointF((size.width() - inner.width()) / 2, (size.height() - inner.height()) / 2), inner);
    painter.setBrush(QColor(0, 0, 0, 16));
    for (int i = 1; i <= 6; ++i) {
        const double grow = i * size.width() * 0.006;
        painter.drawRoundedRect(area.adjusted(-grow, -grow / 2, grow, grow * 2), radius / 2 + grow, radius / 2 + grow);
    }
    paint(art.scaled(inner, Qt::IgnoreAspectRatio, Qt::SmoothTransformation), area, radius / 2);
    return out;
}

} // namespace

Thumbnails::Thumbnails()
{
    m_cache.setMaxCost(192 * 1024);
}

Thumbnails::~Thumbnails()
{
    m_stopping = true;
    m_pool.waitForDone();
}

QQuickImageResponse* Thumbnails::requestImageResponse(const QString& id, const QSize& requestedSize)
{
    auto* response = new Response;
    auto* job = new Job(this, id, requestedSize, response->cancelled);
    QObject::connect(job, &Job::done, response, &Response::finish, Qt::QueuedConnection);
    m_pool.start(job);
    return response;
}

QImage Thumbnails::load(const QString& id, const QSize& requestedSize)
{
    // Qt has already decoded the harmless characters, but never a "%",
    // so decoding once more gives back exactly the URL that was sent.
    QString source = QUrl::fromPercentEncoding(id.toUtf8());
    const bool asPoster = source.startsWith(QLatin1String("poster:"));
    const bool asBackdrop = source.startsWith(QLatin1String("backdrop:"));
    if (asPoster)
        source.remove(0, 7);
    else if (asBackdrop)
        source.remove(0, 9);
    const QUrl url(source);
    if (!url.isLocalFile() || !url.host().isEmpty())
        return {};
    const QFileInfo file(url.toLocalFile());
    const bool misnamed = (asPoster || asBackdrop) && Artwork::isMisnamedJpeg(file);
    if (!misnamed && !Artwork::isRasterFile(file))
        return {};

    // The whole URL, since a replaced cover differs only in its query.
    const QString key = QStringLiteral("%1 %2 %3 %4x%5").arg(asPoster ? 1 : asBackdrop ? 2 : 0).arg(url.toString(QUrl::FullyEncoded))
        .arg(file.lastModified().toMSecsSinceEpoch())
        .arg(requestedSize.width()).arg(requestedSize.height());
    {
        QMutexLocker lock(&m_mutex);
        if (const QImage* found = m_cache.object(key))
            return *found;
    }

    QImageReader reader(file.filePath(), misnamed ? QByteArray("jpeg") : QByteArray());
    if (misnamed)
        reader.setAutoDetectImageFormat(false);
    QImage image;
    if (asPoster) {
        const int width = qBound(16, requestedSize.width(), 2048);
        image = poster(reader, QSize(width, qRound(width / Artwork::posterRatio)));
    } else if (asBackdrop) {
        const QSize full = reader.size();
        if (full.isValid() && full.width() > 192)
            reader.setScaledSize(full.scaled(192, 1024, Qt::KeepAspectRatio).expandedTo({ 1, 1 }));
        const QImage art = reader.read();
        if (!art.isNull()) {
            QImage solid(art.size(), QImage::Format_RGB32);
            solid.fill(QColor(0x18, 0x21, 0x2d));
            QPainter(&solid).drawImage(0, 0, art);
            image = blurred(filling(solid, { 192, 80 }), 14);
        }
    } else {
        const QSize full = reader.size();
        // Either side may be left open. Never enlarge: the scene does that.
        const int width = requestedSize.width() > 0 ? requestedSize.width() : full.width();
        const int height = requestedSize.height() > 0 ? requestedSize.height() : full.height();
        if (full.isValid() && (full.width() > width || full.height() > height))
            reader.setScaledSize(full.scaled(width, height, Qt::KeepAspectRatio).expandedTo({ 1, 1 }));
        image = reader.read();
    }
    if (image.isNull())
        return {};
    // The format the scene graph uploads as is, converted here rather
    // than on the render thread.
    image.convertTo(image.hasAlphaChannel() ? QImage::Format_ARGB32_Premultiplied : QImage::Format_RGB32);

    QMutexLocker lock(&m_mutex);
    m_cache.insert(key, new QImage(image), qMax(1, int(image.sizeInBytes() / 1024)));
    return image;
}

#include "Thumbnails.moc"
