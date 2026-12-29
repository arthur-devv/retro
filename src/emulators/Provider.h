#pragma once
#include <QObject>
#include <QString>

// The boundary between "play this game" and however it is played.
//
// The launcher, the library and the interface only know these types. The
// standalone provider starts another program; a native Libretro provider
// would load a core into Retro and return a session that draws itself.
// Nothing outside this folder should need to change for that.
namespace Emulators {

struct LaunchRequest {
    QString console;        // the library's id for the console
    QString emulator;       // a specific emulator, or empty for the console's own
    QString file;
    bool fullscreen = true;
    bool ignoreFirmware = false;
    QString controller;     // SDL's mapping of the connected controller, if any
};

struct LaunchProblem {
    enum class Kind {
        None,
        Unsupported,        // no provider plays this console, or not on this system
        NotInstalled,
        WrongFile,
        MissingFirmware,
        NeedsInstall,       // an installer the emulator has to unpack first
        MissingLicence,     // installed, but bought games need a licence file
        Busy                // the emulator is being changed right now
    };
    Kind kind = Kind::None;
    QString emulator;
    QString message;

    explicit operator bool() const { return kind != Kind::None; }
};

// One game being played.
class GameSession : public QObject {
    Q_OBJECT
public:
    using QObject::QObject;

    virtual void start() = 0;
    // Ask the emulator to close, or with force end it on the spot.
    virtual void requestStop(bool force) = 0;
    // What to call the emulator in a message.
    virtual QString name() const = 0;
    // What a failing exit status means, when that is known.
    virtual QString explain(int) const { return {}; }

signals:
    void started();
    void failedToStart(const QString& reason);
    void ended(int code, bool crashed);
};

class Provider {
public:
    virtual ~Provider() = default;

    virtual QString kind() const = 0;
    // Could this ever be played here? Looks at the request alone, so a
    // whole library can be asked at once.
    virtual LaunchProblem suits(const LaunchRequest& request) const = 0;
    // Can this be played right now, and if not, why not?
    virtual LaunchProblem check(const LaunchRequest& request) const = 0;
    // Only valid after check() found no problem.
    virtual GameSession* createSession(const LaunchRequest& request, QObject* parent) const = 0;
};

} // namespace Emulators
