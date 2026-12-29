#include "Covers.h"
#include "Game.h"

#include <QBuffer>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImageReader>
#include <QSaveFile>
#include <QUrlQuery>
#include <cstring>

namespace {

QImage decodeCover(const QByteArray& bytes, int previewSize = 0)
{
    QBuffer buffer;
    buffer.setData(bytes);
    buffer.open(QIODevice::ReadOnly);

    QImageReader reader(&buffer);
    reader.setDecideFormatFromContent(true);
    const QByteArray format = reader.format();
    const QList<QByteArray> formats = {"png", "jpeg", "jpg", "webp", "bmp", "gif", "avif"};
    if (!formats.contains(format))
        return {};

    constexpr int maxDimension = 8192;
    constexpr qint64 maxPixels = 16 * 1024 * 1024;
    const QSize size = reader.size();
    if (size.isEmpty() || size.width() > maxDimension || size.height() > maxDimension
        || qint64(size.width()) * size.height() > maxPixels)
        return {};

    if (previewSize > 0 && qMax(size.width(), size.height()) > previewSize)
        reader.setScaledSize(size.scaled(previewSize, previewSize, Qt::KeepAspectRatio));
    reader.setAutoTransform(true);
    QImage image = reader.read();
    // Drop comments and embedded metadata before storing the image.
    if (image.isNull())
        return {};
    QImage clean(image.size(), QImage::Format_ARGB32);
    if (clean.isNull())
        return {};
    image = image.convertToFormat(QImage::Format_ARGB32);
    if (image.isNull())
        return {};
    for (int row = 0; row < clean.height(); ++row)
        std::memcpy(clean.scanLine(row), image.constScanLine(row), size_t(clean.bytesPerLine()));
    return clean;
}

} // namespace

Covers::Covers(const QString& directory, QObject* parent)
    : QObject(parent), m_directory(directory)
{
}

QString Covers::previewSource(const QByteArray& bytes)
{
    const QImage image = decodeCover(bytes, 320);
    QBuffer buffer;
    if (image.isNull() || !buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, "PNG"))
        return {};
    return QStringLiteral("data:image/png;base64,") + QString::fromLatin1(buffer.data().toBase64());
}

QString Covers::legacyScanSource(const QString& path)
{
    if (path.isEmpty())
        return {};
    QFile file(path);
    const QFileInfo info(file);
    if (!info.isFile() || info.size() > Artwork::maxInputBytes || !file.open(QIODevice::ReadOnly)
        || file.peek(3) != QByteArray::fromHex("ffd8ff"))
        return {};
    const QByteArray bytes = file.read(Artwork::maxInputBytes + 1);
    if (file.error() != QFile::NoError || bytes.size() > Artwork::maxInputBytes)
        return {};
    // Give Qt only freshly encoded pixels, never the mismatched source.
    const QImage image = decodeCover(bytes, 2048);
    QBuffer output;
    if (image.isNull() || !output.open(QIODevice::WriteOnly) || !image.save(&output, "JPEG", 95))
        return {};
    return QStringLiteral("data:image/jpeg;base64,") + QString::fromLatin1(output.data().toBase64());
}

QString Covers::pathFor(Game* game) const
{
    if (!game || game->id().isEmpty() || QFileInfo(m_directory).isSymLink())
        return {};
    const QByteArray hash = QCryptographicHash::hash(game->id().toUtf8(),
                                                     QCryptographicHash::Sha256).toHex();
    return QDir(m_directory).filePath(QString::fromLatin1(hash) + QStringLiteral(".png"));
}

bool Covers::has(Game* game) const
{
    const QFileInfo info(pathFor(game));
    return !info.isSymLink() && Artwork::isRasterFile(info);
}

QString Covers::urlFor(Game* game) const
{
    if (!has(game))
        return {};
    return versioned(pathFor(game), game);
}

QString Covers::versioned(const QString& path, Game* game) const
{
    const QFileInfo file(path);
    QUrl url = QUrl::fromLocalFile(file.absoluteFilePath());
    QUrlQuery query;
    query.addQueryItem(QStringLiteral("v"), QString::number(file.lastModified().toMSecsSinceEpoch()));
    // Two replacements can share the same timestamp on coarse filesystems.
    query.addQueryItem(QStringLiteral("r"), QString::number(m_revisions.value(game->id())));
    url.setQuery(query);
    return url.toString(QUrl::FullyEncoded);
}

QString Covers::posterPathFor(Game* game) const
{
    const QFileInfo cover(pathFor(game));
    return cover.filePath().isEmpty() ? QString()
        : QDir(m_directory).filePath(QStringLiteral("portraits/") + cover.completeBaseName() + QStringLiteral(".jpg"));
}

QString Covers::posterFor(Game* game) const
{
    if (!game)
        return {};
    if (const QString own = urlFor(game); !own.isEmpty())
        return own;
    const QFileInfo poster(posterPathFor(game));
    if (!poster.isSymLink() && Artwork::isRasterFile(poster))
        return versioned(poster.filePath(), game);
    const QVariantMap assets = game->assets();
    if (assets.value(QStringLiteral("boxArt")).toString().isEmpty() && !game->legacyScanPath().isEmpty()
        && Artwork::isMisnamedJpeg(QFileInfo(game->legacyScanPath())))
        return QUrl::fromLocalFile(game->legacyScanPath()).toString(QUrl::FullyEncoded);
    for (const char* key : { "boxArt", "boxFront", "autoCover" })
        if (const QString art = assets.value(QLatin1String(key)).toString(); !art.isEmpty())
            return art;
    return {};
}

bool Covers::needsPoster(Game* game) const
{
    if (!game || game->id().isEmpty() || has(game) || QFileInfo::exists(posterPathFor(game)))
        return false;
    const QUrl art(posterFor(game));
    if (!art.isLocalFile())
        return true;
    QImageReader reader(art.toLocalFile());
    if (Artwork::isMisnamedJpeg(QFileInfo(reader.fileName())))
        reader.setFormat("jpeg");
    return !Artwork::fitsPoster(reader.size());
}

bool Covers::writePoster(Game* game, const QByteArray& bytes)
{
    const QString target = game ? posterPathFor(game) : QString();
    const QFileInfo info(target);
    if (target.isEmpty() || info.isSymLink() || bytes.isEmpty() || bytes.size() > maxInputBytes)
        return false;
    const QImage image = decodeCover(bytes, 1200);
    if (!Artwork::fitsPoster(image.size()))
        return false;
    QSaveFile file(target);
    if (!QDir().mkpath(info.absolutePath()) || !file.open(QIODevice::WriteOnly)
        || !image.convertToFormat(QImage::Format_RGB32).save(&file, "JPEG", 92) || !file.commit())
        return false;
    ++m_revisions[game->id()];
    emit changed(game);
    return true;
}

QString Covers::write(Game* game, const QByteArray& bytes)
{
    const QString target = pathFor(game);
    const QFileInfo info(target);
    if (target.isEmpty() || info.isSymLink() || (info.exists() && !info.isFile())) {
        emit failed(game, QStringLiteral("Rift's cover location is unavailable"));
        return {};
    }

    if (bytes.isEmpty() || bytes.size() > maxInputBytes) {
        emit failed(game, QStringLiteral("Cover images must be between 1 byte and 32 MiB"));
        return {};
    }
    const QImage image = decodeCover(bytes);
    if (image.isNull()) {
        emit failed(game, QStringLiteral("The cover is corrupt, too large, or in an unsupported image format"));
        return {};
    }

    QSaveFile file(target);
    if (!QDir().mkpath(m_directory) || !file.open(QIODevice::WriteOnly)
        || !file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner)
        || !image.save(&file, "PNG") || !file.commit()) {
        emit failed(game, QStringLiteral("Could not save the cover in Rift's configuration directory"));
        return {};
    }
    ++m_revisions[game->id()];
    emit changed(game);
    return target;
}

QString Covers::apply(Game* game, const QUrl& source)
{
    if (!source.isLocalFile() || !source.host().isEmpty()) {
        emit failed(game, QStringLiteral("Choose an image on this computer"));
        return {};
    }
    QFile file(source.toLocalFile());
    if (!QFileInfo(file).isFile() || !file.open(QIODevice::ReadOnly)) {
        emit failed(game, QStringLiteral("Could not read the chosen image"));
        return {};
    }
    const QByteArray bytes = file.read(maxInputBytes + 1);
    if (file.error() != QFileDevice::NoError) {
        emit failed(game, QStringLiteral("Could not read the chosen image"));
        return {};
    }
    return write(game, bytes);
}

QUrl Covers::localPreviewUrl(const QUrl& source) const
{
    if (source.isLocalFile() && source.host().isEmpty()
        && Artwork::isRasterFile(QFileInfo(source.toLocalFile())))
        return source;
    return {};
}

bool Covers::reset(Game* game)
{
    const QString target = pathFor(game);
    const QFileInfo info(target);
    if (target.isEmpty() || info.isSymLink()
        || (info.exists() && (!info.isFile() || !QFile::remove(target)))) {
        emit failed(game, QStringLiteral("Could not remove Rift's custom cover"));
        return false;
    }
    emit changed(game);
    return true;
}
