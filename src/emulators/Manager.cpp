#include "Manager.h"
#include "../StateFile.h"
#include "Package.h"
#include "Payload.h"
#include "StandaloneProvider.h"
#include "Version.h"

#include <QDesktopServices>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFutureWatcher>
#include <QJsonObject>
#include <QLocale>
#include <QLockFile>
#include <QNetworkAccessManager>
#include <QProcess>
#include <QUrl>
#include <QtConcurrentRun>
#include <algorithm>
#include <utility>

namespace Emulators {
namespace {

QString join(const QStringList& names) { return names.join(QStringLiteral(", ")); }

QString megabytes(qint64 bytes) { return QLocale().toString(double(bytes) / 1e6, 'f', 1); }

} // namespace

// ── Emulator ─────────────────────────────────────────────────────────

Emulator::Emulator(const Definition& definition, const Host& host, QObject* parent)
    : QObject(parent), m_definition(definition), m_host(host)
{
}

void Emulator::setInstallation(const Installation& installation)
{
    m_installation = installation;

    m_firmware.clear();
    for (const Firmware& firmware : m_definition.firmware) {
        const FirmwareState state = installation ? firmwareState(firmware, installation, m_host) : FirmwareState();
        m_firmware.append(QVariantMap{
            { "name", firmware.name }, { "help", firmware.help }, { "required", firmware.required },
            { "present", state.present }, { "path", state.path },
            { "canImport", installed() && firmware.import != Firmware::Import::None } });
    }
}

QString Emulator::consoles() const
{
    QStringList names;
    for (const Console* console : consolesOf(m_definition.id))
        names.append(console->name);
    return join(names);
}

QString Emulator::evidence() const
{
    switch (m_definition.evidence) {
    case Definition::Evidence::Plays:
        return QStringLiteral("Tested: Rift has started a game or test program in it and returned.");
    case Definition::Evidence::Starts:
        return QStringLiteral("Partly tested: it installs and starts, but running a game is not confirmed.");
    case Definition::Evidence::Unverified:
        break;
    }
    return QStringLiteral("Not tested yet: set up from the project's documentation.");
}

Source Emulator::preferredSource(QString* why) const
{
    QStringList reasons;
    for (const Method& method : m_definition.methods) {
        QString reason;
        if (m_host.supports(method.source, &reason))
            return method.source;
        if (!reasons.contains(reason))
            reasons.append(reason);
    }
    if (why)
        *why = reasons.join(QLatin1Char(' '));
    return Source::None;
}

bool Emulator::updateAvailable() const
{
    if (!m_installation || m_latest.version.isEmpty() || m_latest.source != m_installation.source)
        return false;
    if (m_installation.source == Source::Upstream && !m_latest.published.isEmpty())
        return m_installation.published.isEmpty() || m_latest.published > m_installation.published;
    return !m_installation.version.isEmpty() && compareVersions(m_installation.version, m_latest.version) < 0;
}

QString Emulator::status() const
{
    switch (m_state) {
    case State::Queued:      return QStringLiteral("queued");
    case State::Downloading: return QStringLiteral("downloading");
    case State::Installing:  return QStringLiteral("installing");
    case State::Idle:        break;
    }
    if (!m_error.isEmpty())
        return QStringLiteral("failed");
    if (updateAvailable())
        return QStringLiteral("updateAvailable");
    if (m_installation)
        return QStringLiteral("installed");
    return preferredSource() == Source::None ? QStringLiteral("unsupported") : QStringLiteral("missing");
}

QString Emulator::statusText() const
{
    static const QHash<QString, QString> texts{
        { "queued", "Queued" }, { "downloading", "Downloading" }, { "failed", "Failed" },
        { "updateAvailable", "Update available" }, { "installed", "Installed" },
        { "missing", "Not installed" }, { "unsupported", "Unsupported" } };
    if (m_state == State::Installing)
        return m_action == Action::Uninstall ? QStringLiteral("Removing")
            : m_action == Action::Update ? QStringLiteral("Updating") : QStringLiteral("Installing");
    return texts.value(status());
}

QString Emulator::detail() const
{
    if (m_state == State::Downloading) {
        if (m_total <= 0)
            return QStringLiteral("Looking up the latest release");
        QString text = QStringLiteral("%1 of %2 MB").arg(megabytes(m_received), megabytes(m_total));
        if (m_speed > 0) {
            text += QStringLiteral("  ·  %1 MB/s").arg(megabytes(m_speed));
            const qint64 seconds = (m_total - m_received + m_speed - 1) / m_speed;
            text += seconds < 90 ? QStringLiteral("  ·  %1 s left").arg(seconds)
                                 : QStringLiteral("  ·  %1 min left").arg((seconds + 30) / 60);
        }
        return text;
    }
    if (m_state == State::Installing && !m_cancellable && m_actionSource != Source::Upstream)
        return QStringLiteral("Waiting for the package manager. It cannot be interrupted safely.");
    if (m_state != State::Idle)
        return {};
    if (!m_error.isEmpty())
        return m_error;
    QString why;
    if (!m_installation && preferredSource(&why) == Source::None)
        return why;
    return {};
}

QString Emulator::installedVersion() const
{
    if (!m_installation)
        return {};
    return m_installation.version.isEmpty() ? QStringLiteral("Unknown") : m_installation.version;
}

double Emulator::progress() const
{
    return m_state == State::Downloading && m_total > 0 ? double(m_received) / double(m_total) : -1;
}

bool Emulator::canCancel() const
{
    return m_state == State::Queued || (busy() && m_cancellable);
}

bool Emulator::canUninstall() const
{
    return m_installation && m_installation.source != Source::External;
}

QVariantList Emulator::sources() const
{
    QVariantList list;
    for (const Method& method : m_definition.methods) {
        QString why;
        const bool available = m_host.supports(method.source, &why);
        list.append(QVariantMap{ { "key", sourceKey(method.source) }, { "label", sourceLabel(method.source) },
                                 { "package", method.source == Source::Upstream ? method.release.repository : method.package },
                                 { "available", available }, { "reason", why } });
    }
    return list;
}

bool Emulator::firmwareMissing() const
{
    if (!m_installation)
        return false;
    for (const QVariant& value : m_firmware) {
        const QVariantMap entry = value.toMap();
        if (entry.value("required").toBool() && !entry.value("present").toBool())
            return true;
    }
    return false;
}

QString Emulator::firmwareStatus() const
{
    bool required = false;
    for (const Firmware& firmware : m_definition.firmware)
        required = required || firmware.required;
    if (!required)
        return m_definition.firmware.isEmpty() ? QStringLiteral("Not needed") : QStringLiteral("Optional");
    if (!m_installation)
        return QStringLiteral("Needed");
    return firmwareMissing() ? QStringLiteral("Missing") : QStringLiteral("Ready");
}

QVariantList Emulator::folders() const
{
    QVariantList list;
    if (!m_installation)
        return list;
    const auto add = [this, &list](const QString& label, const QList<Location>& locations) {
        for (const Location& location : locations) {
            const QString path = resolve(location, m_installation, m_host);
            const QString home = m_host.home + QLatin1Char('/');
            list.append(QVariantMap{ { "label", label }, { "path", path },
                                     { "note", path.startsWith(home) ? QStringLiteral("~/") + path.mid(home.size())
                                                                     : path } });
        }
    };
    add(QStringLiteral("Saves"), m_definition.saves);
    if (m_definition.savesBesideGame)
        list.append(QVariantMap{ { "label", "Saves" }, { "path", "" }, { "note", "Beside each game" } });
    add(QStringLiteral("Save states"), m_definition.states);
    add(QStringLiteral("Settings"), m_definition.config);
    add(QStringLiteral("Controllers"), m_definition.controllers);
    return list;
}

// ── Manager ──────────────────────────────────────────────────────────

Manager::Manager(const Host& host, const QString& settingsPath, QObject* parent, QNetworkAccessManager* network)
    : QObject(parent)
    , m_host(host)
    , m_settingsPath(settingsPath)
    , m_network(network ? network : new QNetworkAccessManager(this))
    , m_feed(new ReleaseFeed(m_network, this))
{
    for (const Definition& definition : definitions()) {
        auto* item = new Emulator(definition, m_host, this);
        connect(item, &Emulator::changed, this, &Manager::changed);
        m_items.append(item);
    }
    connect(m_feed, &ReleaseFeed::found, this, [this](const QString& id, const Latest& latest) {
        Emulator* item = emulator(id);
        // The installation may have changed while the answer travelled.
        if (!item || (item->installed() && item->installation().source != latest.source))
            return;
        item->m_latest = latest;
        emit item->changed();
    });
    connect(m_feed, &ReleaseFeed::finished, this, [this](const QString& error) {
        if (error.isEmpty())
            m_checkedAt = QDateTime::currentDateTimeUtc();
        save();
        emit changed();
        if (!m_askedToCheck)
            return;
        m_askedToCheck = false;
        const int updates = updateCount();
        emit notice(!error.isEmpty() ? error
            : updates == 0 ? QStringLiteral("Every emulator is up to date")
            : updates == 1 ? QStringLiteral("1 update available")
                           : QStringLiteral("%1 updates available").arg(updates));
    });
    load();
    locateAll();
}

Manager::~Manager()
{
    // While the network it uses is still there. Jobs know how to stop:
    // a download cleans up, and a package manager is left to finish.
    if (m_job)
        m_job->disconnect(this);
    delete std::exchange(m_job, nullptr);
}

QList<QObject*> Manager::items() const
{
    QList<QObject*> list;
    for (Emulator* item : m_items)
        list.append(item);
    return list;
}

int Manager::installedCount() const
{
    return int(std::count_if(m_items.begin(), m_items.end(), [](const Emulator* e) { return e->installed(); }));
}

int Manager::updateCount() const
{
    return int(std::count_if(m_items.begin(), m_items.end(), [](const Emulator* e) { return e->updateAvailable(); }));
}

int Manager::requiredMissingCount() const
{
    return int(std::count_if(m_items.begin(), m_items.end(),
                             [](const Emulator* e) { return e->required() && !e->installed(); }));
}

Emulator* Manager::emulator(const QString& id) const
{
    for (Emulator* item : m_items)
        if (item->id() == id)
            return item;
    return nullptr;
}

QObject* Manager::find(const QString& id) const { return emulator(id); }

void Manager::setRequired(const QSet<QString>& ids)
{
    for (Emulator* item : m_items) {
        if (item->m_required == ids.contains(item->id()))
            continue;
        item->m_required = !item->m_required;
        emit item->changed();
    }
}

void Manager::setAutoCheck(bool on)
{
    if (m_autoCheck == on)
        return;
    m_autoCheck = on;
    save();
    emit settingsChanged();
}

void Manager::setFullscreen(bool on)
{
    if (m_fullscreen == on)
        return;
    m_fullscreen = on;
    save();
    emit settingsChanged();
}

void Manager::load()
{
    QJsonObject root;
    if (!StateFile::read(m_settingsPath, root))
        return;
    m_autoCheck = root.value("autoCheck").toBool(true);
    m_fullscreen = root.value("fullscreen").toBool(true);
    m_checkedAt = QDateTime::fromString(root.value("checked").toString(), Qt::ISODate);
    const QJsonObject latest = root.value("latest").toObject();
    for (Emulator* item : m_items) {
        const QJsonObject entry = latest.value(item->id()).toObject();
        item->m_latest = { sourceFromKey(entry.value("source").toString()),
                           entry.value("version").toString(), entry.value("published").toString() };
    }
}

void Manager::save()
{
    const bool saved = StateFile::update(m_settingsPath, [this](QJsonObject& root) {
        root.insert("autoCheck", m_autoCheck);
        root.insert("fullscreen", m_fullscreen);
        root.insert("checked", m_checkedAt.toString(Qt::ISODate));
        QJsonObject latest;
        for (const Emulator* item : std::as_const(m_items))
            if (!item->m_latest.version.isEmpty())
                latest.insert(item->id(), QJsonObject{ { "source", sourceKey(item->m_latest.source) },
                                                       { "version", item->m_latest.version },
                                                       { "published", item->m_latest.published } });
        root.insert("latest", latest);
    });
    if (!saved)
        emit notice(QStringLiteral("Could not save emulator preferences (emulators.json)"));
}

void Manager::locateAll()
{
    for (Emulator* item : m_items) {
        Installation found = locate(item->definition(), m_host);
        // Keep what the package manager said last time while it is asked
        // again, so versions do not blink.
        const Installation& known = item->installation();
        const bool sameCopy = found.source == Source::External
            || (found.source == Source::Flatpak && known.source == Source::Flatpak);
        if (found && sameCopy && found.program == known.program)
            found = known;
        item->setInstallation(found);
        emit item->changed();
    }
}

void Manager::refresh()
{
    locateAll();
    const quint64 generation = ++m_generation;
    using Found = QHash<QString, Installation>;
    auto* watcher = new QFutureWatcher<Found>(this);
    connect(watcher, &QFutureWatcher<Found>::finished, this, [this, watcher, generation]() {
        const Found found = watcher->result();
        watcher->deleteLater();
        if (generation != m_generation)
            return;
        for (Emulator* item : m_items) {
            item->setInstallation(found.value(item->id()));
            emit item->changed();
        }
        if (std::exchange(m_checkAfterRefresh, false))
            startCheck(true);
    });
    watcher->setFuture(QtConcurrent::run([host = m_host]() {
        Found found;
        for (const Definition& definition : definitions())
            found.insert(definition.id, locate(definition, host));
        identify(found, host);
        return found;
    }));
}

void Manager::begin()
{
    if (!QDir(m_host.store).entryList(QDir::Dirs | QDir::NoDotAndDotDot).isEmpty()) {
        QLockFile lock(Payload::lockPath(m_host.store));
        lock.setStaleLockTime(0);
        if (lock.tryLock(0))
            for (const Definition& definition : definitions())
                Payload::recover(m_host.store, definition.id);
    }
    // Once a day, and only when there is something to update.
    const bool due = !m_checkedAt.isValid() || m_checkedAt.secsTo(QDateTime::currentDateTimeUtc()) > 24 * 3600;
    m_checkAfterRefresh = m_autoCheck && due && installedCount() > 0;
    refresh();
}

void Manager::checkForUpdates()
{
    m_askedToCheck = true;
    startCheck(false);
}

void Manager::startCheck(bool installedOnly)
{
    if (m_feed->busy())
        return;
    QList<ReleaseFeed::Query> queries;
    for (const Emulator* item : std::as_const(m_items)) {
        const Installation& installed = item->installation();
        if (installedOnly && !installed)
            continue;
        ReleaseFeed::Query query;
        query.id = item->id();
        query.source = installed ? installed.source : item->preferredSource();
        const Method* method = item->definition().method(query.source);
        // Installed packages can differ from the one Retro would pick.
        query.package = !installed.package.isEmpty() ? installed.package : method ? method->package : QString();
        if (query.source == Source::Upstream && method)
            query.release = method->release;
        // The AUR cannot say what a -git package would build today.
        if (query.source == Source::None || query.source == Source::External
            || (query.source == Source::Aur && query.package.endsWith(QLatin1String("-git"))))
            continue;
        queries.append(query);
    }
    m_feed->check(queries);
    emit changed();
}

QVariantMap Manager::plan(const QString& action, const QString& id, const QString& source) const
{
    QStringList ids, body;
    QString title, button, detail = action;
    bool confirm = false;
    const auto result = [&]() {
        return QVariantMap{ { "action", detail }, { "ids", ids }, { "source", source }, { "title", title },
                            { "body", body.join(QStringLiteral("\n\n")) }, { "button", button },
                            { "confirm", confirm } };
    };

    if (action == QLatin1String("uninstall")) {
        const Emulator* item = emulator(id);
        if (!item || !item->canUninstall() || item->busy())
            return result();
        ids = QStringList{ id };
        confirm = true;
        title = QStringLiteral("Remove %1?").arg(item->name());
        button = QStringLiteral("Remove");
        body.append(QStringLiteral("Your saves, save states, settings, controller profiles and firmware stay where they are."));
        const Source from = item->installation().source;
        if (from == Source::System || from == Source::Aur)
            body.append(QStringLiteral("This removes the package %1 for every user of this computer, along with "
                                       "packages only it needs. Your system will ask for permission.")
                            .arg(item->installation().package));
        return result();
    }

    if (action == QLatin1String("update") || action == QLatin1String("updates")) {
        QStringList names, withSystem;
        bool aur = false;
        for (const Emulator* item : m_items) {
            if (item->busy() || !item->updateAvailable() || (action == QLatin1String("update") && item->id() != id))
                continue;
            if (item->installation().source == Source::System) {
                withSystem.append(item->name());
                continue;
            }
            aur = aur || item->installation().source == Source::Aur;
            ids.append(item->id());
            names.append(item->name());
        }
        detail = QStringLiteral("update");
        if (!ids.isEmpty()) {
            title = QStringLiteral("Update %1?").arg(ids.size() == 1 ? names.first()
                        : QStringLiteral("%1 emulators").arg(ids.size()));
            button = QStringLiteral("Update");
            if (ids.size() > 1)
                body.append(join(names) + QLatin1Char('.'));
            body.append(QStringLiteral("Saves and settings are not touched."));
            if (aur)
                body.append(QStringLiteral("AUR packages are build scripts written by other users. They are built "
                                           "without being shown to you first."));
            confirm = aur || !withSystem.isEmpty() || ids.size() > 1;
        } else if (!withSystem.isEmpty()) {
            title = QStringLiteral("Update with your system");
            confirm = true;
        }
        if (!withSystem.isEmpty())
            body.append(QStringLiteral("%1 came from Arch’s repositories, which only support updating everything "
                                       "together. Run sudo pacman -Syu to get the new version.").arg(join(withSystem)));
        return result();
    }

    // install, missing, required
    const bool one = action == QLatin1String("install");
    QHash<Source, QStringList> names;
    QStringList unavailable;
    for (const Emulator* item : m_items) {
        if (item->busy() || item->installed() || (one && item->id() != id)
            || (action == QLatin1String("required") && !item->required()))
            continue;
        QString why;
        Source from = one && !source.isEmpty() ? sourceFromKey(source) : item->preferredSource(&why);
        if (from != Source::None && (!item->definition().method(from) || !m_host.supports(from, &why)))
            from = Source::None;
        if (from == Source::None) {
            unavailable.append(QStringLiteral("%1: %2").arg(item->name(), why));
            continue;
        }
        ids.append(item->id());
        names[from].append(item->name());
    }
    detail = QStringLiteral("install");
    if (ids.isEmpty()) {
        confirm = !unavailable.isEmpty();
        title = QStringLiteral("Nothing to install");
        body = unavailable;
        return result();
    }
    const Emulator* first = emulator(ids.first());
    title = ids.size() == 1 ? QStringLiteral("Install %1?").arg(first->name())
                            : QStringLiteral("Install %1 emulators?").arg(ids.size());
    button = QStringLiteral("Install");
    if (names.contains(Source::System))
        body.append(QStringLiteral("From Arch’s repositories: %1. These are installed for the whole computer, so "
                                   "your system will ask for permission.").arg(join(names.value(Source::System))));
    if (names.contains(Source::Upstream))
        body.append(QStringLiteral("Official release: %1. Rift checks each download against its published "
                                   "checksum and keeps it in your home folder.").arg(join(names.value(Source::Upstream))));
    if (names.contains(Source::Flatpak))
        body.append(QStringLiteral("From Flathub: %1. Installed for your user account. The first one also "
                                   "downloads a shared runtime.").arg(join(names.value(Source::Flatpak))));
    if (names.contains(Source::Aur))
        body.append(QStringLiteral("From the AUR: %1. AUR packages are build scripts written by other users, and "
                                   "they are built without being shown to you first. Read them at "
                                   "aur.archlinux.org before you agree. Your system will ask for permission.")
                        .arg(join(names.value(Source::Aur))));
    for (const QString& reason : std::as_const(unavailable))
        body.append(QStringLiteral("Skipped – %1").arg(reason));
    // One download into the home folder needs no second question.
    confirm = ids.size() > 1 || names.contains(Source::System) || names.contains(Source::Aur);
    return result();
}

void Manager::run(const QVariantMap& plan)
{
    const QString action = plan.value("action").toString();
    if (plan.value("button").toString().isEmpty())
        return;
    const QStringList ids = plan.value("ids").toStringList();
    for (const QString& id : ids) {
        Emulator* item = emulator(id);
        if (!item || item->busy())
            continue;
        if (action == QLatin1String("install")) {
            const Source chosen = sourceFromKey(plan.value("source").toString());
            if (!item->installed())
                enqueue(item, Emulator::Action::Install, chosen == Source::None ? item->preferredSource() : chosen);
        } else if (action == QLatin1String("update")) {
            enqueue(item, Emulator::Action::Update, item->installation().source);
        } else if (action == QLatin1String("uninstall")) {
            enqueue(item, Emulator::Action::Uninstall, item->installation().source);
        }
    }
    startNext();
}

void Manager::enqueue(Emulator* emulator, Emulator::Action action, Source source)
{
    emulator->m_state = Emulator::State::Queued;
    emulator->m_action = action;
    emulator->m_actionSource = source;
    emulator->m_error.clear();
    emulator->m_received = emulator->m_total = emulator->m_speed = 0;

    // Pacman installs share a transaction, and with it one request for
    // permission.
    if (action == Emulator::Action::Install && source == Source::System) {
        for (Change& waiting : m_queue) {
            if (waiting.action == action && waiting.source == source) {
                waiting.emulators.append(emulator);
                emit emulator->changed();
                return;
            }
        }
    }
    m_queue.push_back({ action, source, { emulator } });
    emit emulator->changed();
}

void Manager::startNext()
{
    if (m_job || m_queue.empty())
        return;
    const Change change = m_queue.front();
    m_queue.pop_front();
    Emulator* first = change.emulators.first();

    if (change.action != Emulator::Action::Install && isRunning(first->installation(), m_host)) {
        settle(change, Job::Outcome::Failed,
               QStringLiteral("%1 is running. Close it, then retry.").arg(first->name()));
        return;
    }

    QList<const Definition*> definitions;
    for (const Emulator* item : change.emulators)
        definitions.append(&item->definition());
    m_job = change.action == Emulator::Action::Install
        ? createInstallJob(definitions, change.source, m_host, m_network, this)
        : change.action == Emulator::Action::Update
        ? createUpdateJob(first->definition(), first->installation(), m_host, m_network, this)
        : createRemoveJob(first->definition(), first->installation(), m_host, this);
    if (!m_job) {
        settle(change, Job::Outcome::Failed, QStringLiteral("This source is not available here."));
        return;
    }

    const auto each = [this, change](auto apply) {
        const bool cancellable = m_job && m_job->canCancel();
        for (Emulator* item : change.emulators) {
            apply(item);
            item->m_cancellable = cancellable;
            emit item->changed();
        }
    };
    connect(m_job, &Job::downloading, this, [each](qint64 received, qint64 total, qint64 speed) {
        each([=](Emulator* item) {
            item->m_state = Emulator::State::Downloading;
            item->m_received = received;
            item->m_total = total;
            item->m_speed = speed;
        });
    });
    connect(m_job, &Job::installing, this, [each]() {
        each([](Emulator* item) { item->m_state = Emulator::State::Installing; });
    });
    connect(m_job, &Job::finished, this, [this, change](Job::Outcome outcome, const QString& message) {
        m_job->deleteLater();
        m_job = nullptr;
        settle(change, outcome, message);
    });
    m_job->start();
}

void Manager::settle(const Change& change, Job::Outcome outcome, const QString& message)
{
    for (Emulator* item : change.emulators) {
        item->m_state = Emulator::State::Idle;
        item->m_cancellable = false;
        item->m_error = outcome == Job::Outcome::Failed ? message : QString();
        item->setInstallation(locate(item->definition(), m_host));
        // A command can succeed without leaving anything to start.
        if (outcome == Job::Outcome::Done && change.action != Emulator::Action::Uninstall && !item->installed()) {
            item->m_error = QStringLiteral("The installation finished, but %1 was not found afterwards.")
                                .arg(item->name());
            outcome = Job::Outcome::Failed;
        }
        if (outcome == Job::Outcome::Done)
            item->m_action = Emulator::Action::None;
        emit item->changed();
        if (change.action != Emulator::Action::Uninstall)
            emit settled(item->id(), item->m_error.isEmpty() && outcome == Job::Outcome::Done);
    }
    if (outcome == Job::Outcome::Done && !message.isEmpty())
        emit notice(message);
    refresh();
    QMetaObject::invokeMethod(this, &Manager::startNext, Qt::QueuedConnection);
}

void Manager::retry(const QString& id)
{
    Emulator* item = emulator(id);
    if (!item || item->busy() || item->m_error.isEmpty())
        return;
    // What was found since may have changed what there is to do.
    if ((item->m_action == Emulator::Action::Install) == item->installed()) {
        item->m_error.clear();
        emit item->changed();
        return;
    }
    enqueue(item, item->m_action, item->installed() ? item->installation().source : item->m_actionSource);
    startNext();
}

void Manager::cancel(const QString& id)
{
    Emulator* item = emulator(id);
    if (!item || !item->canCancel())
        return;
    if (item->m_state != Emulator::State::Queued) {
        m_job->cancel();
        return;
    }
    for (auto change = m_queue.begin(); change != m_queue.end(); ++change) {
        if (!change->emulators.removeOne(item))
            continue;
        if (change->emulators.isEmpty())
            m_queue.erase(change);
        break;
    }
    item->m_state = Emulator::State::Idle;
    item->m_action = Emulator::Action::None;
    emit item->changed();
    emit settled(id, false);
}

void Manager::open(const QString& id)
{
    const Emulator* item = emulator(id);
    if (!item || !item->installed() || item->busy())
        return;
    const Command command = launchCommand(item->definition(), item->installation(), {}, false, m_host);
    QProcess process;
    process.setProgram(command.program);
    process.setArguments(command.arguments);
    process.setWorkingDirectory(m_host.home);
    QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
    for (auto it = command.environment.constBegin(); it != command.environment.constEnd(); ++it)
        environment.insert(it.key(), it.value());
    process.setProcessEnvironment(environment);
    if (!process.startDetached())
        emit notice(QStringLiteral("Could not start %1").arg(item->name()));
}

void Manager::openWebsite(const QString& id) const
{
    if (const Emulator* item = emulator(id))
        QDesktopServices::openUrl(QUrl(item->website()));
}

void Manager::openFolder(const QString& id, int index)
{
    const Emulator* item = emulator(id);
    const QString path = item ? item->folders().value(index).toMap().value("path").toString() : QString();
    const QFileInfo info(path);
    const QString folder = info.isFile() ? info.absolutePath() : path;
    if (folder.isEmpty() || !QFileInfo(folder).isDir())
        emit notice(QStringLiteral("This folder appears after the emulator has been used"));
    else
        QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
}

GameSession* Manager::continueIn(Emulator* item, const Command& command, const QString& file)
{
    auto* session = new ProcessSession(command, QFileInfo(file).absolutePath(), item->name(), this);
    connect(session, &GameSession::failedToStart, this, [this, session, item](const QString& reason) {
        session->deleteLater();
        emit notice(QStringLiteral("Could not start %1: %2").arg(item->name(), reason));
    });
    connect(session, &GameSession::ended, this, [this, session]() {
        session->deleteLater();
        refresh();
    });
    session->start();
    emit notice(QStringLiteral("Continue in %1").arg(item->name()));
    return session;
}

bool Manager::installPackage(const QString& id, const QString& file)
{
    Emulator* item = emulator(id);
    if (!item || !item->installed() || item->busy() || item->definition().titles.paths.isEmpty()
        || !QFileInfo(file).isFile())
        return false;
    GameSession* session = continueIn(item, packageCommand(item->definition(), item->installation(), file, m_host), file);
    // An emulator may refuse a file without showing anything.
    connect(session, &GameSession::ended, this, [this, item, file]() {
        const bool there = !installedProgram(readPackage(file), item->definition(), item->installation(), m_host).isEmpty();
        emit notice(there ? QStringLiteral("Installed in %1. The game can be played now").arg(item->name())
                          : QStringLiteral("%1 did not install %2").arg(item->name(), QFileInfo(file).fileName()));
    });
    return true;
}

bool Manager::importFirmware(const QString& id, int index, const QUrl& url)
{
    Emulator* item = emulator(id);
    if (!item || !item->installed() || item->busy() || index < 0 || index >= item->definition().firmware.size())
        return false;
    const Firmware& firmware = item->definition().firmware.at(index);
    const QString file = url.toLocalFile();
    const auto refuse = [this](const QString& reason) {
        emit notice(reason);
        return false;
    };
    if (!acceptsFirmware(firmware, file))
        return refuse(QStringLiteral("This does not look like a %1 file").arg(firmware.name));

    if (firmware.import == Firmware::Import::Emulator) {
        continueIn(item, importCommand(item->definition(), item->installation(), firmware, file, m_host), file);
        return true;
    }
    if (firmware.import != Firmware::Import::Copy)
        return false;

    const QString place = firmwareState(firmware, item->installation(), m_host).path;
    const QString target = firmware.importName.isEmpty()
        ? place + QLatin1Char('/') + QFileInfo(file).fileName() : place;
    if (QFileInfo::exists(target))
        return refuse(QStringLiteral("There is already a file at %1. Move it first to replace it").arg(target));
    // Copied under another name first, so a full disk cannot leave half
    // a file where the emulator will read it.
    const QString partial = target + QStringLiteral(".retro-part");
    QFile::remove(partial);
    if (!QDir().mkpath(QFileInfo(target).absolutePath()) || !QFile::copy(file, partial)
        || !QFile::rename(partial, target)) {
        QFile::remove(partial);
        return refuse(QStringLiteral("Could not copy the file to %1").arg(target));
    }
    QFile::setPermissions(target, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
    item->setInstallation(item->installation());
    emit item->changed();
    emit notice(QStringLiteral("%1 imported").arg(firmware.name));
    return true;
}

} // namespace Emulators
