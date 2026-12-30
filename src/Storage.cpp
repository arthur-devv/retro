#include "Storage.h"

#include <QCoreApplication>
#include <QDesktopServices>
#include <QDir>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QUrl>

#include <utility>

namespace {

QString nameOf(const QStringList& arguments)
{
    const QString first = arguments.value(0);
    return first == QLatin1String("migrate") ? first + QLatin1Char(' ') + arguments.value(1) : first;
}

// These rename, copy or replace files a game may be using.
bool moves(const QString& command)
{
    return command == QLatin1String("migrate apply") || command == QLatin1String("migrate undo")
        || command == QLatin1String("migrate recover") || command == QLatin1String("restore");
}

bool onlyLooks(const QString& command)
{
    return command == QLatin1String("status") || command == QLatin1String("usage");
}

} // namespace

Storage::Storage(const QString& program, const QString& library, bool isConfig, QObject* parent)
    : QObject(parent)
    , m_program(program)
{
    if (!library.isEmpty())
        m_library = { isConfig ? QStringLiteral("--library-config") : QStringLiteral("--library"),
                      QFileInfo(library).absoluteFilePath() };
}

Storage::~Storage()
{
    if (!m_process)
        return;
    m_process->disconnect(this);
    if (moves(m_command)) {
        // Half a migration is worse than none. Without its QProcess the
        // program finishes by itself, and the page shows how it went.
        m_process->setParent(nullptr);
        return;
    }
    m_process->terminate();
    m_process->waitForFinished(3000);
}

QString Storage::find()
{
    const QDir here(QCoreApplication::applicationDirPath());
    for (const QString& folder : { here.filePath(QStringLiteral(RETRO_STORAGE_DIR)), here.path() }) {
        const QFileInfo file(folder + QStringLiteral("/rift-storage"));
        if (file.isFile() && file.isExecutable())
            return file.canonicalFilePath();
    }
    return {};
}

bool Storage::moving() const { return m_process && moves(m_command); }

bool Storage::canCancel() const
{
    // Putting files back always runs to its end.
    return m_process && !m_cancelled && m_command != QLatin1String("migrate undo")
        && m_command != QLatin1String("migrate recover");
}

bool Storage::run(const QStringList& arguments)
{
    const QString command = nameOf(arguments);
    if (m_process && m_next.isEmpty() && !onlyLooks(command) && onlyLooks(m_command)) {
        // Sizes are being counted, which nobody asked for in particular.
        m_next = arguments;
        return true;
    }
    if (!available() || m_process) {
        emit failed(command, QStringLiteral("inUse"),
                    m_process ? QStringLiteral("Rift is still busy with the last request.")
                              : QStringLiteral("This version of Rift was built without storage management."));
        return false;
    }
    if (m_playing && moves(command)) {
        emit failed(command, QStringLiteral("inUse"), QStringLiteral("Close your game first."));
        return false;
    }

    m_command = command;
    m_pending.clear();
    m_answer.clear();
    m_activity.clear();
    m_progress = -1;
    m_cancelled = false;
    m_process = new QProcess(this);
    // A first run may have no library yet.
    const QStringList library = QFileInfo(m_library.value(1)).isFile() ? m_library : QStringList();
    connect(m_process, &QProcess::readyReadStandardOutput, this, &Storage::read);
    connect(m_process, &QProcess::finished, this, &Storage::ended);
    connect(m_process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            ended();
    });
    m_process->setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_process->start(m_program, library + arguments);
    m_process->closeWriteChannel();
    emit busyChanged();
    emit progressChanged();
    return true;
}

void Storage::refresh()
{
    if (available() && !m_process)
        run({ QStringLiteral("status") });
}

void Storage::cancel()
{
    if (!canCancel())
        return;
    m_cancelled = true;
    m_activity = QStringLiteral("Stopping…");
    m_process->terminate();
    emit busyChanged();
    emit progressChanged();
}

void Storage::openFolder(const QString& path)
{
    const QFileInfo info(path);
    const QString folder = info.isDir() ? path : info.absolutePath();
    if (path.isEmpty() || !QFileInfo(folder).isDir())
        emit notice(QStringLiteral("This folder does not exist yet"));
    else
        QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
}

void Storage::read()
{
    m_pending += m_process->readAllStandardOutput();
    qsizetype end;
    while ((end = m_pending.indexOf('\n')) >= 0) {
        const QJsonObject line = QJsonDocument::fromJson(m_pending.left(end)).object();
        m_pending.remove(0, end + 1);
        if (line.value(QLatin1String("type")) == QLatin1String("progress")) {
            const double total = line.value(QLatin1String("total")).toDouble();
            if (!m_cancelled)
                m_activity = line.value(QLatin1String("what")).toString();
            m_progress = total > 0 ? qMin(1.0, line.value(QLatin1String("done")).toDouble() / total) : -1;
            emit progressChanged();
        } else if (!line.isEmpty()) {
            m_answer = line.toVariantMap();
        }
    }
}

void Storage::ended()
{
    if (!m_process)
        return;
    read();
    const QString command = m_command;
    m_process->disconnect(this);
    m_process->deleteLater();
    m_process = nullptr;
    m_command.clear();
    m_activity.clear();
    m_progress = -1;

    const QVariantMap answer = m_answer;
    const bool ok = answer.value(QStringLiteral("type")) == QLatin1String("result");
    const QVariant data = answer.value(QStringLiteral("data"));
    // A status comes with everything that can change it.
    const bool hasStatus = ok && (command == QLatin1String("status") || command == QLatin1String("init")
                                  || command.startsWith(QLatin1String("set-")));
    if (hasStatus)
        m_status = data.toMap();
    if (ok && command == QLatin1String("usage"))
        m_usage = data.toMap();
    emit busyChanged();
    emit progressChanged();
    if (hasStatus)
        emit statusChanged();
    if (ok && command == QLatin1String("usage"))
        emit usageChanged();
    if (moves(command) || command == QLatin1String("import"))
        emit libraryChanged();

    if (ok)
        emit finished(command, data);
    else
        emit failed(command, answer.value(QStringLiteral("kind"), QStringLiteral("io")).toString(),
                    answer.value(QStringLiteral("message"),
                                 QStringLiteral("The storage program stopped unexpectedly.")).toString());
    if (!m_process && !m_next.isEmpty())
        run(std::exchange(m_next, {}));
}
