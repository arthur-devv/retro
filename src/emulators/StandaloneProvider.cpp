#include "StandaloneProvider.h"
#include "MelonControls.h"
#include "Package.h"

#include <QFile>
#include <QFileInfo>
#include <QRegularExpression>

namespace Emulators {
namespace {

const Definition* emulatorFor(const LaunchRequest& request)
{
    if (!request.emulator.isEmpty())
        return definition(request.emulator);
    const Console* found = console(request.console);
    return found ? definition(found->emulator) : nullptr;
}

// The console whose file types apply. A library may give a console any
// id and name the emulator, which leaves every console it plays.
QList<const Console*> consolesFor(const LaunchRequest& request, const Definition& emulator)
{
    const Console* found = console(request.console);
    if (found && found->emulator == emulator.id)
        return { found };
    return consolesOf(emulator.id);
}

Command baseCommand(const Installation& installation, const QString& file, bool writable, const Host& host)
{
    Command command;
    command.program = installation.program;
    if (installation.source == Source::Flatpak) {
        command.arguments << QStringLiteral("run");
        // Several emulators are packaged without access to the home
        // folder. Share just the game's folder for this run, and only
        // let an emulator write there when that is where it saves.
        if (!file.isEmpty())
            command.arguments << QStringLiteral("--filesystem=") + QFileInfo(file).absolutePath()
                    + (writable ? QString() : QStringLiteral(":ro"));
        command.arguments << installation.package;
    } else if (installation.program.endsWith(QLatin1String(".AppImage"), Qt::CaseInsensitive)
               && host.find(QStringLiteral("fusermount3")).isEmpty()
               && host.find(QStringLiteral("fusermount")).isEmpty()) {
        // Without FUSE an AppImage can still unpack itself.
        command.environment.insert(QStringLiteral("APPIMAGE_EXTRACT_AND_RUN"), QStringLiteral("1"));
    }
    return command;
}

bool needsInstall(const LaunchRequest& request, const Definition& emulator)
{
    const QString suffix = QFileInfo(request.file).suffix().toLower();
    for (const Console* console : consolesFor(request, emulator))
        if (console->packages.contains(suffix))
            return true;
    return false;
}

// Failed downloads are often an error page saved under the game's name.
bool isWebPage(const QString& path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return false;
    const QByteArray start = file.read(256).trimmed().toLower();
    return start.startsWith("<!doctype html") || start.startsWith("<html");
}

} // namespace

QString titleId(const QString& file)
{
    static const QRegularExpression pattern(QStringLiteral("/([A-Z]{4}[0-9]{5})/"));
    return pattern.match(file).captured(1);
}

Command launchCommand(const Definition& emulator, const Installation& installation,
                      const QString& file, bool fullscreen, const Host& host)
{
    Command command = baseCommand(installation, file, emulator.savesBesideGame, host);
    if (file.isEmpty()) {
        command.arguments += emulator.open;
        return command;
    }
    const QString title = titleId(file);
    const QStringList form = title.isEmpty() && !emulator.launchFile.isEmpty()
        ? emulator.launchFile : emulator.launch;
    for (const QString& argument : form) {
        // Whole arguments only: a ROM called "{title}" stays itself.
        if (argument == QLatin1String("{fullscreen}"))
            command.arguments += fullscreen ? emulator.fullscreen : emulator.windowed;
        else if (argument == QLatin1String("{file}"))
            command.arguments += file;
        else if (argument == QLatin1String("{folder}"))
            command.arguments += QFileInfo(file).absolutePath();
        else if (argument == QLatin1String("{name}"))
            command.arguments += QFileInfo(file).completeBaseName();
        else if (argument == QLatin1String("{title}"))
            command.arguments += title;
        else
            command.arguments += argument;
    }
    return command;
}

Command importCommand(const Definition&, const Installation& installation,
                      const Firmware& firmware, const QString& file, const Host& host)
{
    Command command = baseCommand(installation, file, false, host);
    for (const QString& argument : firmware.importArguments)
        command.arguments += argument == QLatin1String("{file}") ? file : argument;
    return command;
}

Command packageCommand(const Definition& emulator, const Installation& installation,
                       const QString& file, const Host& host)
{
    Command command = baseCommand(installation, file, false, host);
    for (const QString& argument : emulator.installPackage)
        command.arguments += argument == QLatin1String("{file}") ? file : argument;
    return command;
}

LaunchProblem StandaloneProvider::suits(const LaunchRequest& request) const
{
    using Kind = LaunchProblem::Kind;
    const Definition* emulator = emulatorFor(request);
    if (!emulator)
        return { Kind::Unsupported, {}, QStringLiteral("Retro has no emulator for this console.") };

    const QString suffix = QFileInfo(request.file).suffix().toLower();
    QStringList formats;
    for (const Console* console : consolesFor(request, *emulator)) {
        if (console->blocked.contains(suffix))
            return { Kind::WrongFile, emulator->id, console->blocked.value(suffix) };
        if (console->packages.contains(suffix))
            return {};
        formats += console->formats;
    }
    if (!formats.contains(suffix)) {
        formats.removeDuplicates();
        return { Kind::WrongFile, emulator->id,
                 QStringLiteral("%1 cannot open .%2 files. It plays %3.")
                     .arg(emulator->name, suffix, formats.join(QStringLiteral(", "))) };
    }

    return {};
}

LaunchProblem StandaloneProvider::check(const LaunchRequest& request) const
{
    using Kind = LaunchProblem::Kind;
    if (const LaunchProblem problem = suits(request))
        return problem;

    const Definition* emulator = emulatorFor(request);
    const Installation installation = locate(*emulator, m_host);
    if (!installation) {
        if (!emulator->systems.contains(m_host.os))
            return { Kind::Unsupported, emulator->id,
                     QStringLiteral("Retro cannot manage %1 on this operating system.").arg(emulator->name) };
        return { Kind::NotInstalled, emulator->id,
                 QStringLiteral("%1 is not installed. Install it from Emulators to play this game.")
                     .arg(emulator->name) };
    }

    if (isWebPage(request.file))
        return { Kind::WrongFile, emulator->id,
                 QStringLiteral("%1 is a web page, not a game. Its download probably failed. Replace it with your own copy.")
                     .arg(QFileInfo(request.file).fileName()) };

    if (!request.ignoreFirmware) {
        QStringList missing;
        for (const Firmware& firmware : emulator->firmware)
            if (firmware.required && !firmwareState(firmware, installation, m_host).present)
                missing.append(firmware.name);
        if (!missing.isEmpty())
            return { Kind::MissingFirmware, emulator->id,
                     QStringLiteral("%1 needs files Retro cannot provide: %2.")
                         .arg(emulator->name, missing.join(QStringLiteral(", "))) };
    }

    if (!needsInstall(request, *emulator))
        return {};
    const Package package = readPackage(request.file);
    if (!package)
        return { Kind::WrongFile, emulator->id,
                 QStringLiteral("%1 is damaged, or not a package %2 can install.")
                     .arg(QFileInfo(request.file).fileName(), emulator->name) };
    if (installedProgram(package, *emulator, installation, m_host).isEmpty()) {
        QString message = emulator->packageHelp;
        if (package.encrypted)
            message += QStringLiteral("\n\nThis file is encrypted. Azahar cannot install it unless you decrypt your "
                                      "copy on your own console first.");
        if (missingLicence(package, installation, m_host))
            message += QStringLiteral("\n\nIt is a bought game, so RPCS3 also needs the licence from your own console: "
                                      "%1.rap. In RPCS3, choose File, then Install Packages/Raps/Edats.").arg(package.contentId);
        return { Kind::NeedsInstall, emulator->id, message };
    }
    if (!request.ignoreFirmware && missingLicence(package, installation, m_host))
        return { Kind::MissingLicence, emulator->id,
                 QStringLiteral("The game is installed, but it is a bought game and RPCS3 has no licence for it. Copy "
                                "%1.rap from your own console. In RPCS3, choose File, then Install Packages/Raps/Edats.")
                     .arg(package.contentId) };
    return {};
}

GameSession* StandaloneProvider::createSession(const LaunchRequest& request, QObject* parent) const
{
    const Definition* emulator = emulatorFor(request);
    if (!emulator)
        return nullptr;
    const Installation installation = locate(*emulator, m_host);
    if (emulator->id == QLatin1String("melonds"))
        prepareMelonControls(*emulator, installation, request.controller, m_host);
    // A package stands for the copy that was installed from it.
    const QString installed = needsInstall(request, *emulator)
        ? installedProgram(readPackage(request.file), *emulator, installation, m_host) : QString();
    const QFileInfo file(installed.isEmpty() ? request.file : installed);
    auto* session = new ProcessSession(launchCommand(*emulator, installation, file.absoluteFilePath(),
                                                     request.fullscreen, m_host),
                                       file.absolutePath(), emulator->name, parent);
    QHash<int, QString> exits;
    for (auto it = emulator->exits.constBegin(); it != emulator->exits.constEnd(); ++it)
        exits.insert(it.key(), it->arg(file.completeBaseName()));
    session->setExits(exits);
    return session;
}

} // namespace Emulators
