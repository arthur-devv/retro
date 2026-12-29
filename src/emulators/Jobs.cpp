#include "Jobs.h"
#include "Payload.h"

#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QRegularExpression>
#include <QStorageInfo>
#include <QTemporaryDir>
#include <QTimer>
#include <csignal>
#include <unistd.h>

namespace Emulators {
namespace {

constexpr qint64 metadataLimit = 8 * 1024 * 1024;
constexpr qint64 downloadLimit = 2LL * 1024 * 1024 * 1024;
const QString flathubRepository = QStringLiteral("https://dl.flathub.org/repo/flathub.flatpakrepo");

QNetworkRequest request(const QUrl& url)
{
    QNetworkRequest request(url);
    // GitHub redirects downloads to its file host. Following only to
    // https keeps the whole chain encrypted.
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::NoLessSafeRedirectPolicy);
    request.setTransferTimeout(30000);
    return request;
}

} // namespace

// ── commands ─────────────────────────────────────────────────────────

CommandJob::CommandJob(QList<Command> commands, bool cancellable, QObject* parent)
    : Job(parent), m_commands(std::move(commands)), m_cancellable(cancellable)
{
    // Into a file, not a pipe: a pacman that outlives its helper, or
    // Retro, must not be stopped by output nobody reads any more.
    m_process.setProcessChannelMode(QProcess::MergedChannels);
    m_process.setStandardInputFile(QProcess::nullDevice());
    QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
    environment.insert(QStringLiteral("LC_ALL"), QStringLiteral("C.UTF-8"));
    m_process.setProcessEnvironment(environment);
    // Its own group, so cancelling reaches what the command started.
    m_process.setChildProcessModifier([]() { ::setpgid(0, 0); });

    connect(&m_process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            finish(Outcome::Failed, QStringLiteral("Could not start %1: %2")
                       .arg(QFileInfo(m_program).fileName(), m_process.errorString()));
    });
    connect(&m_process, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
        if (m_cancelled) {
            finish(Outcome::Cancelled);
        } else if (status == QProcess::CrashExit || code != 0) {
            m_output.seek(qMax<qint64>(0, m_output.size() - 16 * 1024));
            finish(Outcome::Failed, explainFailure(m_program, status == QProcess::CrashExit ? -1 : code,
                                                   m_output.readAll()));
        } else {
            next();
        }
    });
}

CommandJob::~CommandJob()
{
    // Retro is quitting. Give a change to the system the time it needs
    // rather than killing it halfway.
    m_process.disconnect(this);
    if (m_process.state() == QProcess::NotRunning)
        return;
    if (m_cancellable && m_process.processId() > 0)
        ::kill(-pid_t(m_process.processId()), SIGINT);
    m_process.waitForFinished(m_cancellable ? 5000 : 10 * 60 * 1000);
}

void CommandJob::start()
{
    if (!m_output.open()) {
        finish(Outcome::Failed, QStringLiteral("Could not create a temporary file."));
        return;
    }
    m_process.setStandardOutputFile(m_output.fileName(), QIODevice::Append);
    emit installing();
    next();
}

void CommandJob::next()
{
    if (m_commands.isEmpty()) {
        finish(Outcome::Done);
        return;
    }
    const Command command = m_commands.takeFirst();
    m_program = command.program;
    m_output.resize(0);
    m_process.start(command.program, command.arguments);
}

void CommandJob::cancel()
{
    if (!m_cancellable || m_finished || m_cancelled)
        return;
    m_cancelled = true;
    if (m_process.processId() > 0)
        ::kill(-pid_t(m_process.processId()), SIGINT);
    QTimer::singleShot(10000, this, [this]() {
        if (!m_finished && m_process.processId() > 0)
            ::kill(-pid_t(m_process.processId()), SIGTERM);
    });
}

void CommandJob::finish(Outcome outcome, const QString& message)
{
    if (m_finished)
        return;
    m_finished = true;
    emit finished(outcome, message);
}

QString explainFailure(const QString& program, int code, const QByteArray& output)
{
    const QString name = QFileInfo(program).fileName();
    const QString text = QString::fromUtf8(output);
    // pkexec reserves these two for itself.
    if (name == QLatin1String("pkexec") && code == 126)
        return QStringLiteral("Permission was not given, so nothing was changed.");
    if (name == QLatin1String("pkexec") && code == 127)
        return QStringLiteral("Permission could not be requested. Check that a polkit agent is running.");
    if (text.contains(QLatin1String("unable to lock database")))
        return QStringLiteral("Another package manager is running. Wait for it to finish, then retry.");
    if (text.contains(QLatin1String("target not found")) || text.contains(QLatin1String("failed retrieving file"))
        || text.contains(QLatin1String("failed to retrieve some files")))
        return QStringLiteral("Your package lists are out of date. Update your system with pacman -Syu, then retry.");
    if (text.contains(QLatin1String("breaks dependency")))
        return QStringLiteral("Another package needs it, so it was not removed.");

    QString last;
    const QStringList lines = text.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    for (const QString& line : lines) {
        if (line.contains(QLatin1String("error"), Qt::CaseInsensitive))
            last = line.trimmed();
    }
    if (last.isEmpty() && !lines.isEmpty())
        last = lines.last().trimmed();
    return last.isEmpty() ? QStringLiteral("%1 exited with status %2.").arg(name).arg(code)
                          : QStringLiteral("%1 failed: %2").arg(name, last.left(200));
}

// ── official releases ────────────────────────────────────────────────

QUrl releaseUrl(const Release& release)
{
    return QUrl(QStringLiteral("https://api.github.com/repos/%1/releases/latest").arg(release.repository));
}

ReleaseInfo parseRelease(const QByteArray& json, const Release& release)
{
    ReleaseInfo info;
    const QJsonObject root = QJsonDocument::fromJson(json).object();
    info.published = root.value("published_at").toString();
    switch (release.version) {
    case Release::Version::Tag:  info.version = root.value("tag_name").toString(); break;
    case Release::Version::Name: info.version = root.value("name").toString(); break;
    case Release::Version::Date: info.version = info.published.left(10); break;
    }
    // "v2.8.2" and shadPS4's "v.0.22.0" are the numbers after the v.
    static const QRegularExpression prefix(QStringLiteral("\\Av\\.?(?=[0-9])"));
    info.version.remove(prefix);

    const QRegularExpression pattern(release.asset);
    const QJsonArray assets = root.value("assets").toArray();
    for (const QJsonValue& value : assets) {
        const QJsonObject asset = value.toObject();
        if (!pattern.match(asset.value("name").toString()).hasMatch())
            continue;
        info.asset = asset.value("name").toString();
        info.url = QUrl(asset.value("browser_download_url").toString(), QUrl::StrictMode);
        info.size = qint64(asset.value("size").toDouble());
        const QString digest = asset.value("digest").toString();
        static const QRegularExpression sha256(QStringLiteral("\\Asha256:([0-9a-f]{64})\\z"));
        info.sha256 = sha256.match(digest).captured(1).toLatin1();
        break;
    }

    if (info.version.isEmpty() || info.published.isEmpty())
        info.error = QStringLiteral("The release information could not be read.");
    else if (info.asset.isEmpty())
        info.error = QStringLiteral("The latest release has no build for this system.");
    else if (info.sha256.isEmpty())
        info.error = QStringLiteral("The latest release has no published checksum, so Rift will not install it.");
    else if (!info.url.isValid() || info.url.scheme() != QLatin1String("https")
             || info.url.host() != QLatin1String("github.com") || info.size <= 0 || info.size > downloadLimit)
        info.error = QStringLiteral("The release information is not what Rift expects.");
    return info;
}

QString explainReply(QNetworkReply* reply)
{
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (status == 403 || status == 429)
        return QStringLiteral("%1 is limiting requests. Try again in an hour.").arg(reply->url().host());
    if (status == 404)
        return QStringLiteral("%1 no longer has this release.").arg(reply->url().host());
    if (status >= 400)
        return QStringLiteral("%1 answered with an error (%2).").arg(reply->url().host()).arg(status);
    if (reply->error() == QNetworkReply::OperationCanceledError)
        return QStringLiteral("The connection to %1 timed out.").arg(reply->url().host());
    return QStringLiteral("Could not reach %1. Check your connection.").arg(reply->url().host());
}

DownloadJob::DownloadJob(const QString& id, const Release& release, const Host& host,
                         QNetworkAccessManager* network, QObject* parent)
    : Job(parent), m_id(id), m_release(release), m_host(host), m_network(network)
{
}

DownloadJob::~DownloadJob()
{
    // Quitting mid-download must not leave half a file behind.
    if (!m_finished) {
        m_finished = true;
        if (m_reply)
            m_reply->abort();
        m_unpacker.disconnect(this);
        if (m_unpacker.state() != QProcess::NotRunning) {
            m_unpacker.kill();
            m_unpacker.waitForFinished(2000);
        }
        m_file.close();
        if (!m_folder.isEmpty())
            QDir(m_folder).removeRecursively();
        QDir().rmdir(Payload::root(m_host.store, m_id));
    }
}

void DownloadJob::start()
{
    const QString root = Payload::root(m_host.store, m_id);
    if (!QDir().mkpath(root)) {
        finish(Outcome::Failed, QStringLiteral("Could not write to %1.").arg(m_host.store));
        return;
    }
    m_lock = std::make_unique<QLockFile>(Payload::lockPath(m_host.store));
    m_lock->setStaleLockTime(0); // a large download outlives the default
    if (!m_lock->tryLock(0)) {
        finish(Outcome::Failed, QStringLiteral("Another Rift window is installing an emulator. "
                                               "Wait for it to finish, then retry."));
        return;
    }
    Payload::clearDownloads(m_host.store, m_id);
    QTemporaryDir folder(root + QStringLiteral("/download-XXXXXX"));
    folder.setAutoRemove(false);
    m_folder = folder.path();
    if (!folder.isValid() || !QDir(m_folder).mkdir(QStringLiteral("app"))) {
        finish(Outcome::Failed, QStringLiteral("Could not write to %1.").arg(root));
        return;
    }

    emit downloading(0, 0, 0);
    m_reply = m_network->get(request(releaseUrl(m_release)));
    m_reply->setParent(this);
    connect(m_reply, &QNetworkReply::finished, this, [this]() {
        QNetworkReply* reply = m_reply;
        m_reply = nullptr;
        reply->deleteLater();
        if (m_finished)
            return;
        const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        if (reply->error() != QNetworkReply::NoError || status != 200) {
            finish(Outcome::Failed, explainReply(reply));
            return;
        }
        const ReleaseInfo info = parseRelease(reply->read(metadataLimit), m_release);
        if (info.error.isEmpty())
            download(info);
        else
            finish(Outcome::Failed, info.error);
    });
}

void DownloadJob::download(const ReleaseInfo& info)
{
    m_info = info;
    // Room for the download and an unpacked copy of it.
    const QStorageInfo storage(m_folder);
    if (storage.isValid() && storage.bytesAvailable() < info.size * 3) {
        finish(Outcome::Failed, QStringLiteral("Not enough free space in %1.").arg(m_host.store));
        return;
    }
    // A fixed name, so nothing in the release decides a path here.
    m_file.setFileName(m_folder + (m_release.member.isEmpty()
        ? QStringLiteral("/app/%1.AppImage").arg(m_id) : QStringLiteral("/archive.zip")));
    if (!m_file.open(QIODevice::WriteOnly)) {
        finish(Outcome::Failed, QStringLiteral("Could not write to %1.").arg(m_folder));
        return;
    }

    m_clock.start();
    m_reply = m_network->get(request(info.url));
    m_reply->setParent(this);
    connect(m_reply, &QNetworkReply::readyRead, this, &DownloadJob::receive);
    connect(m_reply, &QNetworkReply::finished, this, [this]() {
        receive();
        QNetworkReply* reply = m_reply;
        m_reply = nullptr;
        if (!reply)
            return;
        reply->deleteLater();
        if (m_finished)
            return;
        const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        if (reply->error() != QNetworkReply::NoError || status != 200)
            finish(Outcome::Failed, explainReply(reply));
        else
            verify();
    });
}

void DownloadJob::receive()
{
    if (m_finished || !m_reply
        || m_reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt() != 200)
        return;
    const QByteArray bytes = m_reply->readAll();
    m_received += bytes.size();
    if (m_received > m_info.size) {
        finish(Outcome::Failed, QStringLiteral("The download is larger than its release says."));
        return;
    }
    if (m_file.write(bytes) != bytes.size()) {
        finish(Outcome::Failed, QStringLiteral("Could not save the download: %1").arg(m_file.errorString()));
        return;
    }
    m_hash.addData(bytes);

    // Smoothed, or the remaining time jumps about with every packet.
    const qint64 elapsed = m_clock.elapsed();
    if (elapsed >= 250) {
        const double current = 1000.0 * double(m_received - m_measured) / double(elapsed);
        m_speed = m_speed > 0 ? 0.8 * m_speed + 0.2 * current : current;
        m_measured = m_received;
        m_clock.restart();
        emit downloading(m_received, m_info.size, qint64(m_speed));
    }
}

void DownloadJob::verify()
{
    const bool written = m_file.flush();
    m_file.close();
    if (!written || m_received != m_info.size) {
        finish(Outcome::Failed, QStringLiteral("The download is incomplete. Retry to start again."));
        return;
    }
    if (m_hash.result().toHex() != m_info.sha256) {
        finish(Outcome::Failed, QStringLiteral("The download does not match its published checksum, "
                                               "so it was deleted."));
        return;
    }
    emit installing();
    if (m_release.member.isEmpty())
        commit();
    else
        unpack();
}

void DownloadJob::unpack()
{
    const QString target = m_folder + QStringLiteral("/app");
    QString tool = m_host.find(QStringLiteral("bsdtar"));
    QStringList arguments{ QStringLiteral("-xf"), m_file.fileName(), QStringLiteral("-C"), target };
    if (tool.isEmpty()) {
        tool = m_host.find(QStringLiteral("unzip"));
        arguments = QStringList{ QStringLiteral("-q"), m_file.fileName(), QStringLiteral("-d"), target };
    }
    if (tool.isEmpty()) {
        finish(Outcome::Failed, QStringLiteral("Install unzip or bsdtar to unpack this emulator, then retry."));
        return;
    }
    m_unpacker.setStandardInputFile(QProcess::nullDevice());
    connect(&m_unpacker, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            finish(Outcome::Failed, QStringLiteral("Could not unpack the download."));
    });
    connect(&m_unpacker, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
        if (m_finished)
            return;
        if (code != 0 || status != QProcess::NormalExit)
            finish(Outcome::Failed, QStringLiteral("Could not unpack the download."));
        else
            commit();
    });
    m_unpacker.start(tool, arguments);
}

void DownloadJob::commit()
{
    m_committing = true;
    Payload::Receipt receipt;
    receipt.version = m_info.version;
    receipt.published = m_info.published;
    receipt.asset = m_info.asset;
    receipt.sha256 = QString::fromLatin1(m_info.sha256);
    const QString executable = m_release.member.isEmpty() ? m_id + QStringLiteral(".AppImage") : m_release.member;
    QString error;
    if (Payload::commit(m_host.store, m_id, m_folder + QStringLiteral("/app"), executable, receipt, error))
        finish(Outcome::Done);
    else
        finish(Outcome::Failed, error);
}

void DownloadJob::cancel()
{
    if (!m_finished && canCancel())
        finish(Outcome::Cancelled);
}

void DownloadJob::finish(Outcome outcome, const QString& message)
{
    if (m_finished)
        return;
    m_finished = true;
    if (m_reply) {
        QNetworkReply* reply = m_reply;
        m_reply = nullptr;
        reply->disconnect(this);
        reply->abort();
        reply->deleteLater();
    }
    if (m_unpacker.state() != QProcess::NotRunning) {
        m_unpacker.kill();
        m_unpacker.waitForFinished(2000);
    }
    m_file.close();
    if (!m_folder.isEmpty())
        QDir(m_folder).removeRecursively();
    // Gone unless the emulator, or an older version of it, is there.
    QDir().rmdir(Payload::root(m_host.store, m_id));
    m_lock.reset();
    emit finished(outcome, message);
}

RemoveJob::RemoveJob(const QString& id, const Host& host, QObject* parent)
    : Job(parent), m_id(id), m_host(host)
{
}

void RemoveJob::start()
{
    emit installing();
    QLockFile lock(Payload::lockPath(m_host.store));
    lock.setStaleLockTime(0);
    if (!lock.tryLock(0)) {
        emit finished(Outcome::Failed, QStringLiteral("Another Rift window is installing an emulator. "
                                                      "Wait for it to finish, then retry."));
        return;
    }
    QStringList kept;
    QString error;
    const bool removed = Payload::remove(m_host.store, m_id, kept, error);
    lock.unlock();
    if (!removed)
        emit finished(Outcome::Failed, error);
    else
        emit finished(Outcome::Done, kept.isEmpty() ? QString()
            : QStringLiteral("Files the emulator saved were kept in %1.").arg(Payload::app(m_host.store, m_id)));
}

// ── choosing the job ─────────────────────────────────────────────────

QList<Command> installCommands(const QStringList& packages, Source source, const Host& host)
{
    if (packages.isEmpty() || !host.supports(source))
        return {};
    switch (source) {
    case Source::System:
        return { { host.find(QStringLiteral("pkexec")),
                   QStringList{ host.find(QStringLiteral("pacman")), QStringLiteral("-S"), QStringLiteral("--needed"),
                                QStringLiteral("--noconfirm"), QStringLiteral("--") } + packages, {} } };
    case Source::Aur:
        // The helper builds as the user and only installs through pkexec.
        return { { host.aurHelper(),
                   QStringList{ QStringLiteral("-S"), QStringLiteral("--needed"), QStringLiteral("--noconfirm"),
                                QStringLiteral("--sudo"), QStringLiteral("pkexec"), QStringLiteral("--") } + packages, {} } };
    case Source::Flatpak: {
        // The user's own installation, which never needs an administrator.
        const QString flatpak = host.find(QStringLiteral("flatpak"));
        return { { flatpak, { QStringLiteral("remote-add"), QStringLiteral("--user"), QStringLiteral("--if-not-exists"),
                              QStringLiteral("flathub"), flathubRepository }, {} },
                 { flatpak, QStringList{ QStringLiteral("install"), QStringLiteral("--user"),
                                         QStringLiteral("--noninteractive"), QStringLiteral("--assumeyes"),
                                         QStringLiteral("flathub") } + packages, {} } };
    }
    default:
        return {};
    }
}

QList<Command> updateCommands(const Installation& installation, const Host& host)
{
    // Pacman packages are missing on purpose: Arch does not support
    // updating one package on its own.
    if (installation.source == Source::Aur) {
        return installCommands({ installation.package }, Source::Aur, host);
    }
    if (installation.source == Source::Flatpak) {
        return { { installation.program, { QStringLiteral("update"),
                   installation.perUser ? QStringLiteral("--user") : QStringLiteral("--system"),
                   QStringLiteral("--noninteractive"), QStringLiteral("--assumeyes"), installation.package }, {} } };
    }
    return {};
}

QList<Command> removeCommands(const Installation& installation, const Host& host)
{
    switch (installation.source) {
    case Source::System:
    case Source::Aur:
        if (!host.supports(Source::System))
            return {};
        return { { host.find(QStringLiteral("pkexec")),
                   { host.find(QStringLiteral("pacman")), QStringLiteral("-Rs"), QStringLiteral("--noconfirm"),
                     QStringLiteral("--"), installation.package }, {} } };
    case Source::Flatpak:
        // Without --delete-data, so saves in ~/.var/app stay.
        return { { installation.program, { QStringLiteral("uninstall"),
                   installation.perUser ? QStringLiteral("--user") : QStringLiteral("--system"),
                   QStringLiteral("--noninteractive"), QStringLiteral("--assumeyes"), installation.package }, {} } };
    default:
        return {};
    }
}

Job* createInstallJob(const QList<const Definition*>& emulators, Source source, const Host& host,
                      QNetworkAccessManager* network, QObject* parent)
{
    if (emulators.isEmpty() || !host.supports(source))
        return nullptr;
    if (source == Source::Upstream) {
        const Method* method = emulators.first()->method(source);
        return method && emulators.size() == 1
            ? new DownloadJob(emulators.first()->id, method->release, host, network, parent) : nullptr;
    }
    QStringList packages;
    for (const Definition* emulator : emulators) {
        const QString package = emulator->package(source);
        if (package.isEmpty())
            return nullptr;
        packages.append(package);
    }
    const QList<Command> commands = installCommands(packages, source, host);
    // A pacman transaction runs as root and must not be interrupted.
    return commands.isEmpty() ? nullptr : new CommandJob(commands, source != Source::System, parent);
}

Job* createUpdateJob(const Definition& emulator, const Installation& installation, const Host& host,
                     QNetworkAccessManager* network, QObject* parent)
{
    if (installation.source == Source::Upstream)
        return createInstallJob({ &emulator }, Source::Upstream, host, network, parent);
    const QList<Command> commands = updateCommands(installation, host);
    return commands.isEmpty() ? nullptr : new CommandJob(commands, true, parent);
}

Job* createRemoveJob(const Definition& emulator, const Installation& installation, const Host& host, QObject* parent)
{
    if (installation.source == Source::Upstream)
        return new RemoveJob(emulator.id, host, parent);
    const QList<Command> commands = removeCommands(installation, host);
    return commands.isEmpty() ? nullptr
        : new CommandJob(commands, false, parent);
}

} // namespace Emulators
