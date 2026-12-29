#pragma once
#include <QObject>
#include <QPointer>
#include <QElapsedTimer>
#include <QStringList>
#include "emulators/Provider.h"

class Game;

// The request that describes a game to a provider.
Emulators::LaunchRequest launchRequest(const Game* game);

// Runs one game at a time.
class Launcher : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool running READ running NOTIFY runningChanged)

public:
    explicit Launcher(QObject* parent = nullptr);

    Game* activeGame() const;
    // Close the game. Asking again while it is still closing ends it.
    void stop(Game* game);
    bool stopping() const { return m_stopping; }
    bool running() const { return m_session != nullptr; }
    // Who plays the games that have no command of their own. Not owned.
    void setProvider(const Emulators::Provider* provider) { m_provider = provider; }
    void setFullscreen(bool on) { m_fullscreen = on; }
    // SDL's mapping of the connected controller, empty without one.
    void setController(const QString& mapping) { m_controller = mapping; }

public slots:
    void launch(Game* game, bool ignoreFirmware = false);

signals:
    void runningChanged();
    void stoppingChanged();
    void started(Game* game);
    void errorOccurred(const QString& message, Game* game);
    // Not started, for a reason the person can do something about here.
    void needsAttention(const Emulators::LaunchProblem& problem, Game* game);
    void finished(Game* game, int seconds);

private:
    Emulators::GameSession* customSession(Game* game, QString& error);
    void begin(Emulators::GameSession* session, Game* game);
    void cleanUp();

    const Emulators::Provider* m_provider = nullptr;
    Emulators::GameSession* m_session = nullptr;
    bool m_stopping = false;
    bool m_fullscreen = true;
    QString m_controller;
    QPointer<Game> m_game;
    QElapsedTimer m_clock;
};

// Split a legacy command into arguments. Shell expansion and control
// operators are never evaluated by Retro.
QStringList tokenizeCommand(const QString& cmd);

// The executable a launch of this program name would run, or an empty
// string. Absolute paths must be executable files; bare names are looked
// up on the absolute entries of PATH only.
QString resolveProgram(const QString& name);
