#pragma once
#include <QDateTime>
#include <QHash>
#include <QJsonObject>
#include <QObject>
#include <QString>
#include <memory>

class Library;
class Launcher;
class Memory;
class Keys;
class Covers;
class IiDB;
class Portraits;
class Gamepad;
class Catalogue;
class Game;
class Storage;
class QQuickWindow;
namespace Emulators { class Manager; class Provider; }
Q_MOC_INCLUDE("Game.h")

// What the interface sees. One object, deliberately small: the whole
// QML tree only ever needed a handful of entry points.
class Api : public QObject {
    Q_OBJECT
    Q_PROPERTY(QObject* allGames READ allGamesObject CONSTANT)
    Q_PROPERTY(QObject* collections READ collectionsObject CONSTANT)
    Q_PROPERTY(QObject* keys READ keysObject CONSTANT)
    Q_PROPERTY(QObject* memory READ memoryObject CONSTANT)
    Q_PROPERTY(QObject* covers READ coversObject CONSTANT)
    Q_PROPERTY(QObject* iidb READ iidbObject CONSTANT)
    Q_PROPERTY(QObject* portraits READ portraitsObject CONSTANT)
    Q_PROPERTY(QObject* pad READ padObject CONSTANT)
    Q_PROPERTY(QObject* catalogue READ catalogueObject CONSTANT)
    Q_PROPERTY(QObject* emulators READ emulatorsObject CONSTANT)
    Q_PROPERTY(QObject* storage READ storageObject CONSTANT)
    Q_PROPERTY(QString home READ home NOTIFY libraryChanged)
    Q_PROPERTY(QString error READ error NOTIFY libraryChanged)
    // A game is running in its emulator, which one, and whether it has
    // been asked to close.
    Q_PROPERTY(bool playing READ playing NOTIFY playingChanged)
    Q_PROPERTY(Game* activeGame READ activeGame NOTIFY playingChanged)
    Q_PROPERTY(bool stopping READ stopping NOTIFY stoppingChanged)
    Q_PROPERTY(bool refreshing READ refreshing NOTIFY refreshingChanged)
    // Shelf-wide tallies. Summing 117 games in a QML binding would
    // re-run on every unrelated change; these recompute when something
    // that could move them actually moves.
    Q_PROPERTY(int beatenCount READ beatenCount NOTIFY statsChanged)
    Q_PROPERTY(int completedCount READ completedCount NOTIFY statsChanged)
    Q_PROPERTY(qint64 playTimeTotal READ playTimeTotal NOTIFY statsChanged)

public:
    Api(const QString& libraryPath, const QString& configDir,
        const QString& nativeConfigPath, bool allowLegacyLaunch, QObject* parent = nullptr);
    ~Api() override;

    QObject* allGamesObject() const;
    QObject* collectionsObject() const;
    QObject* keysObject() const;
    QObject* memoryObject() const;
    QObject* coversObject() const;
    QObject* iidbObject() const;
    QObject* portraitsObject() const;
    QObject* padObject() const;
    QObject* catalogueObject() const;
    QObject* emulatorsObject() const;
    QObject* storageObject() const;

    QString home() const;
    QString error() const;
    bool playing() const;
    Game* activeGame() const;
    bool stopping() const;
    Q_INVOKABLE void stopGame(Game* game);
    bool refreshing() const { return m_refreshing; }
    int beatenCount() const;
    int completedCount() const;
    qint64 playTimeTotal() const;

    Library* library() const { return m_library; }
    Portraits* portraits() const { return m_portraits; }
    Emulators::Manager* emulators() const { return m_emulators; }
    void setWindow(QQuickWindow* window);
    void saveState();

    // Rescan configured folders or re-read the selected export.
    Q_INVOKABLE void refreshLibrary();
    Q_INVOKABLE bool reload();
    // Play without the firmware the emulator says it needs. Only the
    // person playing can know it is there after all.
    Q_INVOKABLE void launchAnyway(Game* game);

signals:
    void libraryChanged();
    void refreshingChanged();
    void statsChanged();
    void launchFailed(const QString& message, Game* game);
    // The game can be played once its emulator is "missing" no more, or
    // has the "firmware" it needs.
    void launchNeeds(const QString& what, const QString& emulator, const QString& message, Game* game);
    void gameFinished(Game* game, int seconds);
    void notice(const QString& text);
    void playingChanged();
    void stoppingChanged();

private:
    struct SessionChanges {
        qint64 count = 0;
        qint64 seconds = 0;
        QDateTime latest;
    };

    void wireGames();
    void launchGame(Game* game, bool ignoreFirmware = false);
    void assignEmulators();
    void loadState();
    void updateGameState(Game* game, const QJsonObject& fields);
    bool canReload();
    void finishRefresh(bool ok);

    Library* m_library = nullptr;
    Launcher* m_launcher = nullptr;
    Memory* m_memory = nullptr;
    Keys* m_keys = nullptr;
    Covers* m_covers = nullptr;
    IiDB* m_iidb = nullptr;
    Portraits* m_portraits = nullptr;
    Gamepad* m_gamepad = nullptr;
    Catalogue* m_catalogue = nullptr;
    Emulators::Manager* m_emulators = nullptr;
    Storage* m_storage = nullptr;
    std::unique_ptr<Emulators::Provider> m_provider;
    QString m_statePath;
    QString m_cataloguePath;
    QJsonObject m_pendingState;
    QHash<QString, SessionChanges> m_pendingSessions;
    bool m_refreshing = false;
    int m_countBeforeRefresh = 0;
};
