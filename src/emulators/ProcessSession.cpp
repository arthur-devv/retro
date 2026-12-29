#include "ProcessSession.h"

#include <QDir>
#include <QFile>
#include <QMultiHash>

#include <signal.h>
#include <sys/types.h>

namespace Emulators {

ProcessSession::ProcessSession(Command command, const QString& directory, const QString& name, QObject* parent)
    : GameSession(parent), m_command(std::move(command)), m_name(name)
{
    m_process.setProcessChannelMode(QProcess::ForwardedChannels);
    m_process.setWorkingDirectory(directory);
    if (!m_command.environment.isEmpty()) {
        QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
        for (auto it = m_command.environment.constBegin(); it != m_command.environment.constEnd(); ++it)
            environment.insert(it.key(), it.value());
        m_process.setProcessEnvironment(environment);
    }
    connect(&m_process, &QProcess::started, this, &GameSession::started);
    connect(&m_process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            emit failedToStart(m_process.errorString());
    });
    connect(&m_process, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
        emit ended(code, status == QProcess::CrashExit);
    });
}

void ProcessSession::start() { m_process.start(m_command.program, m_command.arguments); }

// The process and everything it started. An emulator behind Flatpak or a
// script is a child of what Retro runs, and would outlive it.
static QList<pid_t> processTree(pid_t root)
{
    QMultiHash<pid_t, pid_t> children;
    const QStringList entries = QDir(QStringLiteral("/proc")).entryList(QDir::Dirs);
    for (const QString& entry : entries) {
        bool numeric = false;
        const pid_t pid = entry.toInt(&numeric);
        QFile stat(QStringLiteral("/proc/%1/stat").arg(entry));
        if (!numeric || !stat.open(QIODevice::ReadOnly))
            continue;
        // "pid (name) state parent …", and the name can hold anything.
        const QByteArray line = stat.readAll();
        const QList<QByteArray> fields = line.mid(line.lastIndexOf(')') + 2).split(' ');
        if (fields.size() > 1)
            children.insert(fields.at(1).toInt(), pid);
    }
    QList<pid_t> tree { root };
    for (qsizetype i = 0; i < tree.size(); ++i)
        tree += children.values(tree.at(i));
    return tree;
}

void ProcessSession::requestStop(bool force)
{
    if (m_process.state() == QProcess::Starting) {
        connect(&m_process, &QProcess::started, this, [this, force]() { requestStop(force); },
                Qt::SingleShotConnection);
        return;
    }
    if (m_process.state() != QProcess::Running || m_process.processId() <= 0)
        return;
    const QList<pid_t> tree = processTree(static_cast<pid_t>(m_process.processId()));
    for (const pid_t pid : tree)
        ::kill(pid, force ? SIGKILL : SIGTERM);
}

} // namespace Emulators
