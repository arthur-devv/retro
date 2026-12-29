#include "Host.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QStandardPaths>
#include <QSysInfo>

namespace Emulators {

QString sourceKey(Source source)
{
    switch (source) {
    case Source::System:   return QStringLiteral("system");
    case Source::Upstream: return QStringLiteral("upstream");
    case Source::Aur:      return QStringLiteral("aur");
    case Source::Flatpak:  return QStringLiteral("flatpak");
    case Source::External: return QStringLiteral("external");
    case Source::None:     break;
    }
    return {};
}

QString sourceLabel(Source source)
{
    switch (source) {
    case Source::System:   return QStringLiteral("Arch package");
    case Source::Upstream: return QStringLiteral("Official release");
    case Source::Aur:      return QStringLiteral("AUR");
    case Source::Flatpak:  return QStringLiteral("Flathub");
    case Source::External: return QStringLiteral("Installed outside Rift");
    case Source::None:     break;
    }
    return {};
}

Source sourceFromKey(const QString& key)
{
    for (const Source source : { Source::System, Source::Upstream, Source::Aur,
                                 Source::Flatpak, Source::External }) {
        if (sourceKey(source) == key)
            return source;
    }
    return Source::None;
}

Host Host::current()
{
    Host host;
#if defined(Q_OS_WIN)
    host.os = QStringLiteral("windows");
#elif defined(Q_OS_MACOS)
    host.os = QStringLiteral("macos");
#elif defined(Q_OS_LINUX)
    host.os = QStringLiteral("linux");
#else
    host.os = QSysInfo::kernelType();
#endif
    host.arch = QSysInfo::currentCpuArchitecture();

    QFile release(QStringLiteral("/etc/os-release"));
    if (release.open(QIODevice::ReadOnly)) {
        const QStringList lines = QString::fromUtf8(release.read(64 * 1024)).split(QLatin1Char('\n'));
        for (const QString& line : lines) {
            const qsizetype equals = line.indexOf(QLatin1Char('='));
            QString value = line.mid(equals + 1).trimmed();
            if (value.size() > 1 && (value.startsWith(QLatin1Char('"')) || value.startsWith(QLatin1Char('\''))))
                value = value.mid(1, value.size() - 2);
            if (line.startsWith(QLatin1String("ID=")))
                host.distro = value;
            else if (line.startsWith(QLatin1String("ID_LIKE=")))
                host.like = value.split(QLatin1Char(' '), Qt::SkipEmptyParts);
        }
    }

    host.home = QDir::homePath();
    const auto xdg = [&host](const char* name, const QString& fallback) {
        const QString value = qEnvironmentVariable(name);
        return QDir::isAbsolutePath(value) ? value : host.home + fallback;
    };
    host.configHomeSet = QDir::isAbsolutePath(qEnvironmentVariable("XDG_CONFIG_HOME"));
    host.configHome = xdg("XDG_CONFIG_HOME", QStringLiteral("/.config"));
    host.dataHome = xdg("XDG_DATA_HOME", QStringLiteral("/.local/share"));
    host.store = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation)
        + QStringLiteral("/emulators");

    // Relative PATH entries are ignored for the same reason the launcher
    // ignores them: a ROM folder must never supply an executable.
    const QStringList path = qEnvironmentVariable("PATH").split(QDir::listSeparator());
    for (const QString& directory : path)
        if (QDir::isAbsolutePath(directory))
            host.path.append(directory);

    host.flatpakRoots = { host.dataHome + QStringLiteral("/flatpak"),
                          QStringLiteral("/var/lib/flatpak") };
    return host;
}

QString Host::find(const QString& program) const
{
    if (program.isEmpty() || program.contains(QLatin1Char('/')) || path.isEmpty())
        return {};
    return QStandardPaths::findExecutable(program, path);
}

bool Host::usesPacman() const
{
    // SteamOS calls itself Arch-like, but its system partition is
    // read-only and replaced on every update.
    return os == QLatin1String("linux") && distro != QLatin1String("steamos")
        && (distro == QLatin1String("arch") || like.contains(QStringLiteral("arch")))
        && !find(QStringLiteral("pacman")).isEmpty();
}

QString Host::aurHelper() const
{
    if (!usesPacman())
        return {};
    const QString paru = find(QStringLiteral("paru"));
    return paru.isEmpty() ? find(QStringLiteral("yay")) : paru;
}

bool Host::supports(Source source, QString* why) const
{
    const auto no = [why](const QString& reason) {
        if (why)
            *why = reason;
        return false;
    };
    if (os != QLatin1String("linux"))
        return no(QStringLiteral("Rift can only install emulators on Linux for now."));
    if (arch != QLatin1String("x86_64"))
        return no(QStringLiteral("Rift can only install emulators on x86-64 for now."));

    switch (source) {
    case Source::System:
    case Source::Aur:
        if (!usesPacman())
            return no(QStringLiteral("This source needs Arch Linux."));
        if (find(QStringLiteral("pkexec")).isEmpty())
            return no(QStringLiteral("Install polkit so Rift can ask for permission to install packages."));
        if (source == Source::Aur && aurHelper().isEmpty())
            return no(QStringLiteral("Install paru or yay to use the AUR."));
        return true;
    case Source::Flatpak:
        return !find(QStringLiteral("flatpak")).isEmpty()
            || no(QStringLiteral("Install flatpak to use Flathub."));
    case Source::Upstream:
        return true;
    case Source::External:
    case Source::None:
        break;
    }
    return no(QStringLiteral("Rift cannot install from here."));
}

} // namespace Emulators
