#include "Game.h"
#include "Covers.h"
#include "Collection.h"
#include <QDir>
#include <QJsonObject>
#include <QJsonArray>
#include <QUrl>
#include <limits>

static QString assetUrl(const QString& path)
{
    return QDir::isAbsolutePath(path) && !path.contains(QChar::Null)
        ? QUrl::fromLocalFile(path).toString(QUrl::FullyEncoded) : QString();
}

static QVariantMap readAssets(const QJsonObject& j)
{
    const QJsonObject a = j.value("assets").toObject();
    QVariantMap out;
    for (const QString& key : { QStringLiteral("boxFront"), QStringLiteral("autoCover"),
                                QStringLiteral("boxArt"), QStringLiteral("logo") }) {
        out.insert(key, assetUrl(a.value(key).toString()));
    }
    QStringList shots;
    const QJsonArray arr = a.value("screenshots").toArray();
    for (const QJsonValue& v : arr) {
        const QString url = assetUrl(v.toString());
        if (!url.isEmpty())
            shots << url;
    }
    out.insert(QStringLiteral("screenshots"), shots);
    return out;
}

Game::Game(const QJsonObject& j, Collection* collection, QObject* parent)
    : QObject(parent)
    , m_id(j.value("id").toString())
    , m_title(j.value("title").toString())
    , m_sortBy(j.value("sortTitle").toString())
    , m_franchise(j.value("franchise").toString())
    , m_summary(j.value("summary").toString())
    , m_description(j.value("description").toString())
    , m_developer(j.value("developer").toString())
    , m_publisher(j.value("publisher").toString())
    , m_genre(j.value("genre").toString())
    , m_file(j.value("file").toString())
    , m_blocked(j.value("blocked").toString())
    , m_emulator(j.value("emulator").toString())
    , m_players(qMax(1, j.value("players").toInt(1)))
    , m_releaseYear(qBound(0, j.value("releaseYear").toInt(), 9999))
    , m_timeToBeat(qMax(0, j.value("timeToBeat").toInt()))
    , m_collection(collection)
{
    if (m_sortBy.isEmpty())
        m_sortBy = m_title;
    const QJsonObject compatibility = j.value("compatibility").toObject();
    const QString rating = compatibility.value("rating").toString();
    if (QStringList{"perfect", "great", "playable", "issues", "broken"}.contains(rating))
        m_compatibility = {{"rating", rating},
                           {"source", compatibility.value("source").toString()},
                           {"estimate", compatibility.value("estimate").toBool()}};
    const qint64 added = j.value("added").toInteger();
    if (added > 0 && added <= 253402300799LL)
        m_added = QDateTime::fromSecsSinceEpoch(added);
    const QString rel = j.value("release").toString();
    if (!rel.isEmpty())
        m_release = QDateTime::fromString(rel.left(10), QStringLiteral("yyyy-MM-dd"));
    if (!m_release.isValid() && m_releaseYear > 0)
        m_release = QDateTime(QDate(m_releaseYear, 1, 1), QTime(0, 0));
    else if (m_release.isValid() && m_releaseYear == 0)
        m_releaseYear = m_release.date().year();
    const QJsonArray tags = j.value("tags").toArray();
    for (const QJsonValue& tag : tags) {
        const QString text = tag.toString().simplified();
        if (!text.isEmpty() && m_tags.size() < 16)
            m_tags << text.left(64);
    }
    m_assets = readAssets(j);
    m_legacyScan = j.value("legacyScan").toString();
}

QString Game::legacyScan() const
{
    // Decode only when this game's details are opened.
    return Covers::legacyScanSource(m_legacyScan);
}

void Game::setBlocked(const QString& reason)
{
    if (m_blocked == reason)
        return;
    m_blocked = reason;
    emit blockedChanged();
}

void Game::setFavorite(bool v)
{
    if (m_favorite == v)
        return;
    m_favorite = v;
    emit favoriteChanged();
}

const QStringList& Game::statuses()
{
    static const QStringList all { QStringLiteral("playing"), QStringLiteral("unplayed"),
                                   QStringLiteral("beaten"), QStringLiteral("completed") };
    return all;
}

QString Game::status() const
{
    if (!m_status.isEmpty())
        return m_status;
    return m_playCount > 0 ? QStringLiteral("playing") : QStringLiteral("unplayed");
}

void Game::setStatus(const QString& status)
{
    if (!statuses().contains(status) || status == this->status())
        return;
    m_status.clear();
    if (status != this->status())
        m_status = status;
    emit statusChosen();
    emit statusChanged();
}

void Game::restoreStatus(const QString& chosen)
{
    const QString before = status();
    m_status = statuses().contains(chosen) ? chosen : QString();
    if (status() != before)
        emit statusChanged();
}

void Game::setTimeToBeat(int seconds)
{
    const int clean = seconds > 0 ? seconds : 0;
    if (m_ownTimeToBeat == clean)
        return;
    m_ownTimeToBeat = clean;
    emit timeToBeatChanged();
}

void Game::restoreTimeToBeat(int seconds)
{
    setTimeToBeat(seconds);
}

void Game::restoreStats(int count, int seconds, const QDateTime& last)
{
    const QString before = status();
    m_playCount = qMax(0, count);
    m_playTime = qMax(0, seconds);
    m_lastPlayed = last;
    emit statsChanged();
    if (status() != before)
        emit statusChanged();
}

void Game::recordSession(int seconds)
{
    // A session shorter than this is a launch that failed or a mistake,
    // not play — counting it would make "last played" lie.
    if (seconds < 5)
        return;
    const QString before = status();
    constexpr int max = std::numeric_limits<int>::max();
    if (m_playCount < max)
        ++m_playCount;
    m_playTime += qMin(seconds, max - m_playTime);
    m_lastPlayed = QDateTime::currentDateTime();
    // Playing a game set back to "not started" starts it.
    if (m_status == QLatin1String("unplayed")) {
        m_status.clear();
        emit statusChosen();
    }
    emit statsChanged();
    if (status() != before)
        emit statusChanged();
}

void Game::launch()
{
    emit launchRequested(this);
}
