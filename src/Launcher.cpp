#include "Launcher.h"
#include "Collection.h"
#include "Game.h"
#include "emulators/ProcessSession.h"

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QRegularExpression>
#include <QStandardPaths>
#include <limits>
#include <utility>

QStringList tokenizeCommand(const QString& command)
{
    if (command.contains(QChar::Null))
        return {};

    QStringList result;
    QString current;
    QChar quote;
    bool inArgument = false;

    for (qsizetype i = 0; i < command.size(); ++i) {
        const QChar c = command.at(i);
        if (c == QLatin1Char('\\') && quote != QLatin1Char('\'')) {
            if (i + 1 == command.size())
                return {};
            const QChar next = command.at(i + 1);
            if (quote.isNull() || QStringLiteral("\\\"$`\n").contains(next)) {
                ++i;
                if (next != QLatin1Char('\n')) {
                    current += next;
                    inArgument = true;
                }
                continue;
            }
        }
        if (!quote.isNull()) {
            if (c == quote)
                quote = QChar();
            else
                current += c;
        } else if (c == QLatin1Char('"') || c == QLatin1Char('\'')) {
            quote = c;
            inArgument = true;
        } else if (c.isSpace()) {
            if (inArgument) {
                result.append(current);
                current.clear();
                inArgument = false;
            }
        } else {
            current += c;
            inArgument = true;
        }
    }

    if (!quote.isNull())
        return {};
    if (inArgument)
        result.append(current);
    return result;
}

namespace {

QString substituteFileArguments(const QString& argument, const QFileInfo& file)
{
    static const QRegularExpression placeholder(QStringLiteral("\\{file\\.(path|name|basename|dir)\\}"));
    const QHash<QString, QString> replacements{
        { QStringLiteral("path"), file.absoluteFilePath() },
        { QStringLiteral("name"), file.fileName() },
        { QStringLiteral("basename"), file.completeBaseName() },
        { QStringLiteral("dir"), file.absolutePath() }
    };
    QString result;
    qsizetype end = 0;
    auto matches = placeholder.globalMatch(argument);
    while (matches.hasNext()) {
        const QRegularExpressionMatch match = matches.next();
        result += argument.mid(end, match.capturedStart() - end);
        result += replacements.value(match.captured(1));
        end = match.capturedEnd();
    }
    return result + argument.mid(end);
}

QString findProgram(const QString& name)
{
    if (QDir::isAbsolutePath(name)) {
        const QFileInfo file(name);
        return file.isFile() && file.isExecutable() ? file.absoluteFilePath() : QString();
    }
    if (name.contains(QLatin1Char('/')))
        return {};

    // Ignore empty and relative PATH entries. A launch should never pick up
    // an executable from the checkout or ROM directory by accident.
    QStringList directories;
    const QStringList path = qEnvironmentVariable("PATH").split(QDir::listSeparator());
    for (const QString& directory : path) {
        if (QDir::isAbsolutePath(directory))
            directories.append(directory);
    }
    if (directories.isEmpty())
        return {};
    return QStandardPaths::findExecutable(name, directories);
}

} // namespace

QString resolveProgram(const QString& name)
{
    return findProgram(name);
}

Launcher::Launcher(QObject* parent) : QObject(parent) {}

Emulators::LaunchRequest launchRequest(const Game* game)
{
    Emulators::LaunchRequest request;
    if (game->collection())
        request.console = game->collection()->shortName();
    request.emulator = game->emulator();
    request.file = game->file();
    return request;
}

void Launcher::launch(Game* game, bool ignoreFirmware)
{
    if (!game || m_session)
        return;

    const auto fail = [this, game](const QString& message) {
        emit errorOccurred(message, game);
    };
    if (!game->playable()) {
        fail(game->blocked().isEmpty() ? QStringLiteral("No launch command for this game.")
                                      : game->blocked());
        return;
    }

    const QFileInfo file(game->file());
    if (!file.isFile() || !file.isReadable()) {
        fail(QStringLiteral("The ROM file is missing or unreadable: %1").arg(game->file()));
        return;
    }

    if (game->launchCommand().isEmpty()) {
        using Kind = Emulators::LaunchProblem::Kind;
        Emulators::LaunchRequest request = launchRequest(game);
        request.fullscreen = m_fullscreen;
        request.ignoreFirmware = ignoreFirmware;
        request.controller = m_controller;
        const Emulators::LaunchProblem problem = m_provider ? m_provider->check(request)
            : Emulators::LaunchProblem{ Kind::Unsupported, {}, QStringLiteral("No emulator for this game.") };
        if (problem.kind == Kind::NotInstalled || problem.kind == Kind::MissingFirmware
            || problem.kind == Kind::NeedsInstall || problem.kind == Kind::MissingLicence)
            emit needsAttention(problem, game);
        else if (problem)
            fail(problem.message);
        else
            begin(m_provider->createSession(request, this), game);
        return;
    }

    QString error;
    if (Emulators::GameSession* session = customSession(game, error))
        begin(session, game);
    else
        fail(error);
}

Emulators::GameSession* Launcher::customSession(Game* game, QString& error)
{
    const QFileInfo file(game->file());
    Emulators::Command command;
    command.arguments = game->launchCommand();
    const QString name = command.arguments.takeFirst();
    command.program = findProgram(name);
    if (command.program.isEmpty()) {
        error = QStringLiteral("Cannot find executable %1. Check the emulator path or PATH.").arg(name);
        return nullptr;
    }
    for (QString& argument : command.arguments)
        argument = substituteFileArguments(argument, file);
    return new Emulators::ProcessSession(command, file.absolutePath(), name, this);
}

Game* Launcher::activeGame() const { return m_game.data(); }

void Launcher::stop(Game* game)
{
    if (!game || game != m_game || !m_session)
        return;
    const bool force = m_stopping;
    m_stopping = true;
    if (!force)
        emit stoppingChanged();
    m_session->requestStop(force);
}

void Launcher::begin(Emulators::GameSession* session, Game* game)
{
    using Emulators::GameSession;
    m_game = game;
    m_session = session;

    connect(session, &GameSession::started, this, [this]() {
        m_clock.start();
        emit started(m_game);
    });
    connect(session, &GameSession::failedToStart, this, [this, session](const QString& reason) {
        const QString message = QStringLiteral("Could not start %1: %2").arg(session->name(), reason);
        const QPointer<Game> game = m_game;
        cleanUp();
        emit errorOccurred(message, game);
    });
    connect(session, &GameSession::ended, this, [this, session](int code, bool crashed) {
        const QPointer<Game> game = m_game;
        if (!m_stopping && (crashed || code != 0)) {
            const QString known = crashed ? QString() : session->explain(code);
            const QString message = !known.isEmpty() ? known
                : crashed ? QStringLiteral("%1 stopped unexpectedly.").arg(session->name())
                : QStringLiteral("%1 exited with status %2.").arg(session->name()).arg(code);
            cleanUp();
            emit errorOccurred(message, game);
            return;
        }
        const int seconds = static_cast<int>(qMin<qint64>(m_clock.elapsed() / 1000,
                                                        std::numeric_limits<int>::max()));
        if (game)
            game->recordSession(seconds);
        cleanUp();
        emit finished(game, seconds);
    });

    emit runningChanged();
    session->start();
}

void Launcher::cleanUp()
{
    m_session->deleteLater();
    m_session = nullptr;
    const bool stopped = std::exchange(m_stopping, false);
    m_game.clear();
    emit runningChanged();
    if (stopped)
        emit stoppingChanged();
}
