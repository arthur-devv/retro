#include "EmulatorFixture.h"
#include "Launcher.h"
#include "emulators/MelonControls.h"
#include "emulators/Package.h"
#include "emulators/Payload.h"
#include "emulators/StandaloneProvider.h"
#include "emulators/Version.h"

#include <QSet>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTest>
#include <QtEndian>

using namespace Emulators;
using Fixture::Machine;
using Fixture::Network;

class EmulatorTests : public QObject {
    Q_OBJECT

private slots:
    void registryIsSound();
    void consolesShareEmulators();
    void versions_data();
    void versions();
    void installMethodSelection();
    void unsupportedSystems();
    void detectsInstallations();
    void readsPackageManagers();
    void launchArguments_data();
    void launchArguments();
    void launchDetails();
    void melonControls();
    void melonControlsAreAddedOnce();
    void launchProblems();
    void readsPackages();
    void packagesAreInstalledThenPlayed();
    void explainsExitStatuses();
    void firmware();
    void releaseMetadata();
    void officialInstallUpdateAndRemove();
    void failedInstallIsCleanedUpAndRetried();
    void cancelsDownloads();
    void quittingLetsPacmanFinish();
    void failedUpdateKeepsTheOldVersion();
    void interruptedUpdateRecovers();
    void unpacksArchives();
    void packagesShareOnePermission();
    void permissionAndCommandFailures();
    void neverTouchesRunningOrForeignInstallations();
    void updateChecks();
    void settingsPersist();
    void firmwareImport();
    void firmwareImportKeepsExistingFiles();
};

#ifndef Q_MOC_RUN
namespace {

const QString mgbaRepository = QStringLiteral("mgba-emu/mgba");
const QByteArray program = "#!/bin/sh\nexit 0\n";

QString settings(const Machine& machine) { return machine.path("config/emulators.json"); }

bool idle(const Manager& manager) { return !manager.busy(); }

void run(Manager& manager, const QString& action, const QString& id = {}, const QString& source = {})
{
    manager.run(manager.plan(action, id, source));
}

Installation installed(Source source, const QString& path, const QString& package = {})
{
    Installation result;
    result.source = source;
    result.program = path;
    result.package = package;
    return result;
}

} // namespace
#endif

void EmulatorTests::registryIsSound()
{
    const QStringList problems = validateRegistry();
    QVERIFY2(problems.isEmpty(), qPrintable(problems.join('\n')));
    QCOMPARE(definitions().size(), 20);
    QCOMPARE(consoles().size(), 22);
    QVERIFY(!definition("retroarch"));
}

void EmulatorTests::consolesShareEmulators()
{
    const QHash<QString, QString> expected{
        { "nes", "mesen" }, { "gb", "sameboy" }, { "gbc", "sameboy" }, { "snes", "snes9x" },
        { "ps1", "duckstation" }, { "n64", "rmg" }, { "ps2", "pcsx2" }, { "gba", "mgba" },
        { "gamecube", "dolphin" }, { "wii", "dolphin" }, { "xbox", "xemu" }, { "nds", "melonds" },
        { "psp", "ppsspp" }, { "xbox360", "xenia" }, { "ps3", "rpcs3" }, { "n3ds", "azahar" },
        { "psvita", "vita3k" }, { "wiiu", "cemu" }, { "ps4", "shadps4" }, { "switch", "eden" },
        { "arcade", "mame" }, { "megadrive", "blastem" } };
    QCOMPARE(consoles().size(), expected.size());
    for (const Console& c : consoles())
        QCOMPARE(c.emulator, expected.value(c.id));
    QCOMPARE(console("PSX"), console("ps1"));
    QCOMPARE(console("genesis"), console("megadrive"));
    QVERIFY(!console("saturn"));

    // Two consoles that share an emulator ask for it once.
    Machine machine;
    QVERIFY(machine.program("flatpak"));
    Network network;
    Manager manager(machine.host, settings(machine), nullptr, &network);
    manager.setRequired({ console("gb")->emulator, console("gbc")->emulator, console("wii")->emulator,
                          console("gamecube")->emulator });
    QCOMPARE(manager.requiredMissingCount(), 2);
    QCOMPARE(manager.plan("required").value("ids").toStringList(), (QStringList{ "sameboy", "dolphin" }));
}

void EmulatorTests::versions_data()
{
    QTest::addColumn<QString>("left");
    QTest::addColumn<QString>("right");
    QTest::addColumn<int>("expected");
    QTest::newRow("equal") << "1.2.3" << "1.2.3" << 0;
    QTest::newRow("v prefix") << "v2.8.2" << "2.8.2" << 0;
    QTest::newRow("numbers, not text") << "1.9" << "1.10" << -1;
    QTest::newRow("longer is newer") << "1.2" << "1.2.1" << -1;
    QTest::newRow("epoch wins") << "1:1.0-1" << "9.0-1" << 1;
    QTest::newRow("package release") << "0.10.5-2" << "0.10.5-3" << -1;
    QTest::newRow("release only on one side") << "0.10.5-2" << "0.10.5" << 0;
    QTest::newRow("dates") << "2026-09-01" << "2026-12-01" << -1;
}

void EmulatorTests::versions()
{
    QFETCH(QString, left);
    QFETCH(QString, right);
    QFETCH(int, expected);
    const auto sign = [](int value) { return (value > 0) - (value < 0); };
    QCOMPARE(sign(compareVersions(left, right)), expected);
    QCOMPARE(sign(compareVersions(right, left)), -expected);
}

void EmulatorTests::installMethodSelection()
{
    Machine arch;
    QVERIFY(arch.addPacman());
    QVERIFY(arch.program("flatpak"));
    QVERIFY(arch.program("yay"));
    Network network;
    Manager manager(arch.host, settings(arch), nullptr, &network);
    const auto source = [](const Manager& m, const char* id) { return m.emulator(id)->preferredSource(); };
    QCOMPARE(source(manager, "mgba"), Source::System);
    QCOMPARE(source(manager, "duckstation"), Source::Upstream);
    QCOMPARE(source(manager, "sameboy"), Source::Flatpak);
    // The AUR is offered, but never picked while anything else works.
    for (const Definition& d : definitions())
        QVERIFY(manager.emulator(d.id)->preferredSource() != Source::Aur);

    Machine debian("debian");
    QVERIFY(debian.program("flatpak"));
    Manager other(debian.host, settings(debian), nullptr, &network);
    QCOMPARE(source(other, "mgba"), Source::Upstream);
    QCOMPARE(source(other, "dolphin"), Source::Flatpak);

    // SteamOS says it is like Arch and must not be changed with pacman.
    Machine deck("steamos");
    deck.host.like = { "arch" };
    QVERIFY(deck.addPacman());
    QVERIFY(!deck.host.supports(Source::System));

    // A chosen source is used, and one that is not offered is refused.
    QVariantMap plan = manager.plan("install", "mgba", "flatpak");
    QVERIFY(plan.value("body").toString().contains("Flathub"));
    plan = manager.plan("install", "mesen", "flatpak");
    QVERIFY(plan.value("button").toString().isEmpty());
    // Anything that asks for administrator rights is confirmed first.
    QVERIFY(manager.plan("install", "mgba").value("confirm").toBool());
    QVERIFY(manager.plan("install", "sameboy", "aur").value("confirm").toBool());
    QVERIFY(manager.plan("install", "sameboy", "aur").value("body").toString().contains("build scripts"));

    const auto commands = installCommands({ "mgba-qt", "snes9x-gtk" }, Source::System, arch.host);
    QCOMPARE(commands.size(), 1);
    QVERIFY(commands.first().program.endsWith("/pkexec"));
    QCOMPARE(commands.first().arguments.mid(1), (QStringList{ "-S", "--needed", "--noconfirm", "--",
                                                             "mgba-qt", "snes9x-gtk" }));
    for (const Command& command : installCommands({ "a.b.C" }, Source::Flatpak, arch.host))
        QVERIFY(command.arguments.contains("--user"));
}

void EmulatorTests::unsupportedSystems()
{
    Network network;
    for (int i = 0; i < 2; ++i) {
        Machine machine;
        if (i == 0)
            machine.host.os = "windows";
        else
            machine.host.arch = "arm64";
        Manager manager(machine.host, settings(machine), nullptr, &network);
        for (const Definition& d : definitions()) {
            QCOMPARE(manager.emulator(d.id)->status(), QString("unsupported"));
            QVERIFY(!manager.emulator(d.id)->detail().isEmpty());
        }
        const QVariantMap plan = manager.plan("missing");
        QVERIFY(plan.value("button").toString().isEmpty());
        QVERIFY(plan.value("ids").toStringList().isEmpty());
        manager.run(plan);
        QVERIFY(idle(manager));
    }
    QVERIFY(network.requests.isEmpty());
}

void EmulatorTests::detectsInstallations()
{
    Machine machine;
    const Definition& mgba = *definition("mgba");
    const Definition& dolphin = *definition("dolphin");
    QVERIFY(!locate(mgba, machine.host));

    // KDE's file manager is not the emulator.
    QVERIFY(machine.program("dolphin"));
    QVERIFY(!locate(dolphin, machine.host));

    QVERIFY(machine.program("flatpak", R"(printf 'org.DolphinEmu.dolphin-emu\t2609\tuser\n')" "\n"));
    QVERIFY(Fixture::write(machine.path("home/.local/share/flatpak/app/org.DolphinEmu.dolphin-emu/current/x"), "x"));
    Installation found = locate(dolphin, machine.host);
    QCOMPARE(found.source, Source::Flatpak);
    QVERIFY(found.perUser);

    // Something on PATH comes before a Flatpak.
    QVERIFY(machine.program("dolphin-emu"));
    found = locate(dolphin, machine.host);
    QCOMPARE(found.source, Source::External);

    // Pacman knows whose it is, and which packages are foreign.
    QVERIFY(machine.addPacman());
    QVERIFY(machine.program("mgba-qt"));
    QVERIFY(Fixture::write(machine.path("foreign"), "mgba-qt\n"));
    QHash<QString, Installation> all{ { "dolphin", found }, { "mgba", locate(mgba, machine.host) } };
    identify(all, machine.host);
    QCOMPARE(all.value("dolphin").source, Source::System);
    QCOMPARE(all.value("dolphin").version, QString("1.0-1"));
    QCOMPARE(all.value("mgba").source, Source::Aur);
}

void EmulatorTests::readsPackageManagers()
{
    const auto owners = parsePacmanOwners("/usr/bin/dolphin-emu is owned by dolphin-emu 1:2609-1\n"
                                          "error: No package owns /opt/x\n");
    QCOMPARE(owners.size(), 1);
    QCOMPARE(owners.value("/usr/bin/dolphin-emu").second, QString("1:2609-1"));

    const auto apps = parseFlatpakList("a.b.C\t1.2\tsystem\na.b.C\t1.3\tuser\nd.e.F\t\tsystem\nbroken\n");
    QCOMPARE(apps.size(), 2);
    QCOMPARE(apps.value("a.b.C").first, QString("1.3"));
    QVERIFY(apps.value("d.e.F").first.isEmpty());

    QCOMPARE(parseArchVersion(R"({"results":[{"repo":"extra-testing","epoch":1,"pkgver":"9","pkgrel":"1"},
                                              {"repo":"extra","epoch":1,"pkgver":"2609","pkgrel":"2"}]})"),
             QString("1:2609-2"));
    QVERIFY(parseArchVersion("not json").isEmpty());
    QCOMPARE(parseAurVersions(R"({"results":[{"Name":"xemu-bin","Version":"0.8-1"}]})").value("xemu-bin"),
             QString("0.8-1"));
    QCOMPARE(parseFlathubVersion(R"({"releases":[{"version":"2.0"},{"version":"1.0"}]})"), QString("2.0"));
}

void EmulatorTests::launchArguments_data()
{
    QTest::addColumn<QStringList>("windowed");
    QTest::addColumn<QStringList>("fullscreen");
    const QString f = "/roms/A Game; $(x).rom";
    const auto add = [](const char* id, const QStringList& windowed, const QStringList& fullscreen) {
        QTest::newRow(id) << windowed << fullscreen;
    };
    add("mesen", { f }, { "--fullscreen", f });
    add("sameboy", { f }, { "--fullscreen", f });
    add("snes9x", { f }, { f });
    add("duckstation", { "-batch", "--", f }, { "-batch", "-fullscreen", "--", f });
    add("rmg", { "--nogui", "--quit-after-emulation", f },
        { "--fullscreen", "--nogui", "--quit-after-emulation", f });
    add("pcsx2", { "-batch", "--", f }, { "-batch", "-fullscreen", "--", f });
    add("mgba", { f }, { "-f", f });
    add("dolphin", { "--batch", "--exec", f },
        { "--batch", "--config", "Dolphin.Display.Fullscreen=True", "--exec", f });
    add("xemu", { "-dvd_path", f }, { "-full-screen", "-dvd_path", f });
    add("melonds", { f }, { "--fullscreen", f });
    add("ppsspp", { "--pause-menu-exit", f }, { "--fullscreen", "--pause-menu-exit", f });
    add("xenia", { f }, { "--fullscreen=true", f });
    add("rpcs3", { "--no-gui", f }, { "--no-gui", "--fullscreen", f });
    add("azahar", { f }, { "-f", f });
    add("vita3k", { f }, { "--fullscreen", f });
    add("cemu", { "--game", f }, { "--fullscreen", "--game", f });
    add("shadps4", { "--game", f }, { "--fullscreen", "true", "--game", f });
    add("eden", { "-g", f }, { "-f", "-g", f });
    add("mame", { "-window", "-skip_gameinfo", "-rompath", "/roms", "A Game; $(x)" },
        { "-nowindow", "-skip_gameinfo", "-rompath", "/roms", "A Game; $(x)" });
    add("blastem", { f }, { "-f", f });
}

void EmulatorTests::launchArguments()
{
    QFETCH(QStringList, windowed);
    QFETCH(QStringList, fullscreen);
    const Machine machine;
    const Definition& emulator = *definition(QString::fromLatin1(QTest::currentDataTag()));
    const Installation native = installed(Source::System, "/usr/bin/emulator");
    const QString file = "/roms/A Game; $(x).rom";
    Command command = launchCommand(emulator, native, file, false, machine.host);
    QCOMPARE(command.program, native.program);
    QCOMPARE(command.arguments, windowed);
    QCOMPARE(launchCommand(emulator, native, file, true, machine.host).arguments, fullscreen);

    // The same after "flatpak run", with only the game's folder shared.
    const Installation flatpak = installed(Source::Flatpak, "/usr/bin/flatpak", "a.b.C");
    command = launchCommand(emulator, flatpak, file, true, machine.host);
    QCOMPARE(command.arguments.mid(0, 3),
             (QStringList{ "run", emulator.savesBesideGame ? "--filesystem=/roms" : "--filesystem=/roms:ro", "a.b.C" }));
    QCOMPARE(command.arguments.mid(3), fullscreen);
}

void EmulatorTests::launchDetails()
{
    Machine machine;
    const Installation native = installed(Source::System, "/usr/bin/vita3k");
    // Installed Vita games start by title ID, which is in their path.
    QCOMPARE(launchCommand(*definition("vita3k"), native, "/vita/ux0/app/PCSE00001/eboot.bin", true,
                           machine.host).arguments, (QStringList{ "--fullscreen", "-r", "PCSE00001" }));
    // A name that looks like a placeholder is only a name.
    QCOMPARE(launchCommand(*definition("mgba"), native, "/roms/{fullscreen}.gba", false, machine.host).arguments,
             QStringList{ "/roms/{fullscreen}.gba" });
    // Without FUSE, AppImages unpack themselves.
    const Installation image = installed(Source::Upstream, "/store/x.AppImage");
    QCOMPARE(launchCommand(*definition("cemu"), image, "/a.wua", true, machine.host)
                 .environment.value("APPIMAGE_EXTRACT_AND_RUN"), QString("1"));
    QVERIFY(machine.program("fusermount3"));
    QVERIFY(launchCommand(*definition("cemu"), image, "/a.wua", true, machine.host).environment.isEmpty());
}

void EmulatorTests::melonControls()
{
    // A Switch Pro read by SDL itself: a newer SDL calls the d-pad a hat,
    // the one in the official release calls it buttons 11 to 14.
    const QString pro = "0500d71f7e0500000920000000006803,*,a:b0,b:b1,back:b4,dpdown:h0.4,dpleft:h0.8,"
                        "dpright:h0.2,dpup:h0.1,leftshoulder:b9,leftx:a0,lefty:a1,rightshoulder:b10,"
                        "start:b6,x:b2,y:b3,misc1:b11,platform:Linux,";
    QHash<QString, int> expected{ { "A", 0 }, { "B", 1 }, { "X", 2 }, { "Y", 3 }, { "L", 9 }, { "R", 10 },
                                  { "Select", 4 }, { "Start", 6 }, { "Up", 17891339 }, { "Down", 16842764 },
                                  { "Left", 1114125 }, { "Right", 65550 } };
    QCOMPARE(melonButtons(pro, Source::Upstream), expected);
    expected["Up"] = 0x1110101;
    expected["Down"] = 0x1010104;
    expected["Left"] = 0x110108;
    expected["Right"] = 0x10102;
    QCOMPARE(melonButtons(pro, Source::Aur), expected);

    // Through the kernel's driver the numbers are the same everywhere.
    const QString xbox = "030000005e0400008e02000010010000,Xbox 360,a:b0,b:b1,back:b6,dpup:h0.1,leftshoulder:b4,"
                         "leftx:a0,lefty:a1~,start:b7,x:b2,y:b3,platform:Linux,";
    const auto buttons = melonButtons(xbox, Source::Upstream);
    QCOMPARE(buttons, melonButtons(xbox, Source::Flatpak));
    QCOMPARE(buttons.value("Start"), 7);
    QCOMPARE(buttons.value("Up"), 0x1010101);   // the axis is upside down
    QCOMPARE(buttons.value("Down"), 0x111FFFF); // only the stick
    QVERIFY(!buttons.contains("R"));
    // A d-pad that is an axis leaves no room for the stick.
    QCOMPARE(melonButtons("030000005e0400008e02000010010000,x,dpup:-a5,lefty:a1", Source::System).value("Up"),
             0x511FFFF);

    // Numbers nobody can vouch for are not guessed.
    QVERIFY(melonButtons({}, Source::Upstream).isEmpty());
    QVERIFY(melonButtons("garbage", Source::Upstream).isEmpty());
    QVERIFY(melonButtons(QString(pro).replace("7e050000092", "341200000921"), Source::Upstream).isEmpty());

    const QString unset = "[Instance0.Keyboard]\nA = -1\nHK_Lid = -1\n\n[Instance0.Joystick]\nA = -1\nHK_Lid = 5\n\n[LAN]\nA = 1\n";
    const QString filled = withMelonControls(unset, expected);
    QVERIFY(filled.contains("[Instance0.Joystick]\nB = 1\n"));
    QVERIFY(filled.contains("\nA = 0\nHK_Lid = 5\n\n[LAN]\nA = 1\n"));
    QVERIFY(filled.contains(QString("\nA = %1\nHK_Lid = -1\n").arg(int(Qt::Key_X))));
    QCOMPARE(withMelonControls(filled, buttons), filled);
    // melonDS crashes on saving if the parent section is only implied.
    QVERIFY(withMelonControls({}, expected).startsWith("[Instance0]\n\n[Instance0.Keyboard]\n"));
    QCOMPARE(withMelonControls("[Instance0]\nJoystickID = 0\n", expected).count("[Instance0]"), 1);
    // One button is enough to say the person has been here.
    const QString own = "[Instance0.Keyboard]\nB = 90\n[Instance0.Joystick]\nA = -1\nB = 7\n";
    QCOMPARE(withMelonControls(own, expected), own);
    const QString inlined = "Instance0 = { JoystickID = 0 }\n";
    QCOMPARE(withMelonControls(inlined, expected), inlined);
}

void EmulatorTests::melonControlsAreAddedOnce()
{
    Machine machine;
    QVERIFY(machine.program("melonDS"));
    const StandaloneProvider provider(machine.host);
    const QString folder = machine.path("home/.config/melonDS/"), path = folder + "melonDS.toml";
    LaunchRequest request;
    request.console = "nds";
    request.file = machine.path("a.nds");
    const auto prepare = [&]() { delete provider.createSession(request, nullptr); };

    // An older version's settings are melonDS's to import.
    QVERIFY(Fixture::write(folder + "melonDS.ini", "x"));
    prepare();
    QVERIFY(!QFile::exists(path));
    QVERIFY(QFile::remove(folder + "melonDS.ini"));

    // Without a controller the keyboard is ready, and a controller
    // connected for a later game still gets its turn.
    prepare();
    QVERIFY(Fixture::read(path).contains("[Instance0.Keyboard]"));
    QVERIFY(!Fixture::read(path).contains("[Instance0.Joystick]"));
    request.controller = "030000005e0400008e02000010010000,Xbox 360,a:b0,b:b1,";
    prepare();
    const QByteArray settings = Fixture::read(path);
    QVERIFY(settings.contains("[Instance0.Joystick]\nA = 0\nB = 1\n"));
    request.controller.replace("a:b0", "a:b5");
    prepare();
    QCOMPARE(Fixture::read(path), settings);
}

void EmulatorTests::launchProblems()
{
    using Kind = LaunchProblem::Kind;
    Machine machine;
    const StandaloneProvider provider(machine.host);
    const auto kind = [&provider](const QString& console, const QString& file) {
        LaunchRequest request;
        request.console = console;
        request.file = file;
        return provider.check(request).kind;
    };
    QCOMPARE(kind("saturn", "/a.zip"), Kind::Unsupported);
    QCOMPARE(kind("gba", "/a.txt"), Kind::WrongFile);
    QCOMPARE(kind("n3ds", "/a.zcia"), Kind::WrongFile);
    QCOMPARE(kind("n3ds", "/a.cia"), Kind::NotInstalled);
    QCOMPARE(kind("gba", "/A.GBA"), Kind::NotInstalled);
    QVERIFY(machine.program("mgba-qt"));
    QCOMPARE(kind("gba", "/a.gba"), Kind::None);

    // An error page saved as a ROM is not handed to the emulator.
    const QString page = machine.path("page.gba");
    QVERIFY(Fixture::write(page, "\n<!DOCTYPE HTML>\n<html>"));
    QCOMPARE(kind("gba", page), Kind::WrongFile);

    // A library may use its own console id with a named emulator.
    LaunchRequest request;
    request.console = "my-handheld";
    request.emulator = "mgba";
    request.file = "/a.gba";
    QVERIFY(!provider.check(request));

    QVERIFY(machine.program("eden"));
    request = {};
    request.console = "switch";
    request.file = "/a.xci";
    const LaunchProblem problem = provider.check(request);
    QCOMPARE(problem.kind, Kind::MissingFirmware);
    QVERIFY(problem.message.contains("prod.keys"));
    request.ignoreFirmware = true;
    QVERIFY(!provider.check(request));
}

void EmulatorTests::readsPackages()
{
    const Machine machine;
    const QString pkg = machine.path("Game.PKG"), cia = machine.path("game.cia");
    QVERIFY(!readPackage(pkg));

    QVERIFY(Fixture::write(pkg, Fixture::pkg(1, "EP0102-NPEB00037_00-ABCDEFGH00000000", 2)));
    Package package = readPackage(pkg);
    QCOMPARE(package.format, Package::Format::Ps3);
    QCOMPARE(package.title, QString("NPEB00037"));
    QVERIFY(package.licensed);
    QVERIFY(Fixture::write(pkg, Fixture::pkg(1, "EP0102-NPEB00037_00-ABCDEFGH00000000", 3)));
    QVERIFY(!readPackage(pkg).licensed);
    QVERIFY(Fixture::write(pkg, Fixture::pkg(2, "HP9000-PCSD00001_00-0000000000000000", 2)));
    QCOMPARE(readPackage(pkg).format, Package::Format::Vita);

    QVERIFY(Fixture::write(cia, Fixture::cia(0x0004000000076500, 3, false)));
    package = readPackage(cia);
    QCOMPARE(package.format, Package::Format::Ctr);
    QCOMPARE(package.title, QString("0004000000076500"));
    QCOMPARE(package.program, 3u);
    QVERIFY(!package.encrypted);
    QVERIFY(Fixture::write(cia, Fixture::cia(0x0004000000076500, 3, true)));
    QVERIFY(readPackage(cia).encrypted);

    // The title becomes part of a path, and anything may be cut short.
    QVERIFY(Fixture::write(pkg, Fixture::pkg(1, "EP0102-../../../_00-ABCDEFGH00000000", 2)));
    QVERIFY(!readPackage(pkg));
    const QByteArray whole = Fixture::cia(0x0004000000076500, 3, false);
    for (const int size : { 0, 4, 0x20, 0x2040, 0x2100, int(whole.size()) - 1 }) {
        QVERIFY(Fixture::write(cia, whole.left(size)));
        QVERIFY(!readPackage(cia));
    }
    QVERIFY(Fixture::write(cia, "text"));
    QVERIFY(!readPackage(cia));
}

void EmulatorTests::packagesAreInstalledThenPlayed()
{
    using Kind = LaunchProblem::Kind;
    Machine machine;
    const QByteArray log = QFile::encodeName(machine.path("log"));
    for (const char* name : { "rpcs3", "azahar", "vita3k" })
        QVERIFY(machine.program(name, "echo \"$@\" >> '" + log + "'\n"));
    const QString config = machine.path("home/.config/"), data = machine.path("home/.local/share/");
    QVERIFY(Fixture::write(config + "rpcs3/dev_flash/vsh/etc/version.txt", "x"));
    QVERIFY(Fixture::write(data + "Vita3K/Vita3K/os0/x", "x"));
    const StandaloneProvider provider(machine.host);
    const auto played = [&](const LaunchRequest& request) {
        QFile::remove(QString::fromLocal8Bit(log));
        QScopedPointer<GameSession> session(provider.createSession(request, nullptr));
        QSignalSpy ended(session.data(), &GameSession::ended);
        session->start();
        return ended.wait() ? QString::fromUtf8(machine.log()).trimmed() : QString();
    };

    LaunchRequest request;
    request.fullscreen = false;
    request.console = "ps3";
    request.file = machine.path("ps3.pkg");
    QVERIFY(Fixture::write(request.file, "text"));
    QCOMPARE(provider.check(request).kind, Kind::WrongFile);
    QVERIFY(Fixture::write(request.file, Fixture::pkg(1, "EP0102-NPEB00037_00-ABCDEFGH00000000", 2)));
    LaunchProblem problem = provider.check(request);
    QCOMPARE(problem.kind, Kind::NeedsInstall);
    QVERIFY(problem.message.contains("EP0102-NPEB00037_00-ABCDEFGH00000000.rap"));
    const QString eboot = config + "rpcs3/dev_hdd0/game/NPEB00037/USRDIR/EBOOT.BIN";
    QVERIFY(Fixture::write(eboot, "x"));
    QCOMPARE(provider.check(request).kind, Kind::MissingLicence);
    QVERIFY(Fixture::write(config + "rpcs3/dev_hdd0/home/00000001/exdata/EP0102-NPEB00037_00-ABCDEFGH00000000.rap", "x"));
    QCOMPARE(provider.check(request).kind, Kind::None);
    QCOMPARE(played(request), "--no-gui " + eboot);

    request.console = "n3ds";
    request.file = machine.path("a.cia");
    QVERIFY(Fixture::write(request.file, Fixture::cia(0x0004000000076500, 3, true)));
    problem = provider.check(request);
    QCOMPARE(problem.kind, Kind::NeedsInstall);
    QVERIFY(problem.message.contains("encrypted"));
    const QString zeros(32, '0');
    const QString app = data + "azahar-emu/sdmc/Nintendo 3DS/" + zeros + "/" + zeros
        + "/title/00040000/00076500/content/00000003.app";
    QVERIFY(Fixture::write(app, "x"));
    QCOMPARE(provider.check(request).kind, Kind::None);
    QCOMPARE(played(request), app);

    request.console = "psvita";
    request.file = machine.path("vita.pkg");
    QVERIFY(Fixture::write(request.file, Fixture::pkg(2, "HP9000-PCSD00001_00-0000000000000000", 2)));
    problem = provider.check(request);
    QCOMPARE(problem.kind, Kind::NeedsInstall);
    QVERIFY(problem.message.contains("zRIF"));
    QVERIFY(Fixture::write(data + "Vita3K/Vita3K/ux0/app/PCSD00001/eboot.bin", "x"));
    QCOMPARE(provider.check(request).kind, Kind::None);
    QCOMPARE(played(request), QString("-r PCSD00001"));

    // Retro hands over the file where the emulator takes one, and opens
    // it where only its menu does.
    Network network;
    Manager manager(machine.host, settings(machine), nullptr, &network);
    QFile::remove(QString::fromLocal8Bit(log));
    QSignalSpy notices(&manager, &Manager::notice);
    QVERIFY(manager.installPackage("rpcs3", machine.path("ps3.pkg")));
    QTRY_COMPARE(notices.count(), 2);
    QVERIFY(notices.last().first().toString().startsWith("Installed in RPCS3"));
    QTRY_COMPARE(machine.log(), "--installpkg " + QFile::encodeName(machine.path("ps3.pkg")) + "\n");
    QFile::remove(QString::fromLocal8Bit(log));
    QVERIFY(manager.installPackage("vita3k", machine.path("vita.pkg")));
    QTRY_COMPARE(machine.log(), QByteArray("\n"));
    QVERIFY(QFile::remove(app));
    notices.clear();
    QVERIFY(manager.installPackage("azahar", machine.path("a.cia")));
    QTRY_VERIFY(notices.count() && notices.last().first().toString().contains("did not install a.cia"));
    QVERIFY(!manager.installPackage("rpcs3", machine.path("gone.pkg")));
    QVERIFY(!manager.installPackage("mgba", machine.path("ps3.pkg")));
}

void EmulatorTests::explainsExitStatuses()
{
    Machine machine;
    QVERIFY(machine.program("mame", "exit 2\n"));
    LaunchRequest request;
    request.console = "arcade";
    request.file = machine.path("somegame.zip");
    const StandaloneProvider provider(machine.host);
    QScopedPointer<GameSession> session(provider.createSession(request, nullptr));
    QSignalSpy ended(session.data(), &GameSession::ended);
    session->start();
    QVERIFY(ended.wait());
    QVERIFY(session->explain(ended.first().first().toInt()).contains("no complete set for somegame"));
    QVERIFY(session->explain(1).isEmpty());
}

void EmulatorTests::firmware()
{
    Machine machine;
    const Installation native = installed(Source::Upstream, "/x");
    const Firmware& bios = definition("duckstation")->firmware.first();
    QVERIFY(!firmwareState(bios, native, machine.host).present);
    const QString folder = machine.path("home/.local/share/duckstation/bios");
    QVERIFY(Fixture::write(folder + "/readme.txt", "not a BIOS"));
    QVERIFY(!firmwareState(bios, native, machine.host).present);
    QVERIFY(Fixture::write(folder + "/bios.bin", QByteArray(0x80000, 'x')));
    QVERIFY(firmwareState(bios, native, machine.host).present);
    // An exported XDG_CONFIG_HOME moves DuckStation's folder.
    machine.host.configHomeSet = true;
    QVERIFY(!firmwareState(bios, native, machine.host).present);

    // Paths chosen in the emulator itself.
    const Firmware& disk = definition("xemu")->firmware.last();
    QVERIFY(!firmwareState(disk, native, machine.host).present);
    QVERIFY(Fixture::write(machine.path("disk.qcow2"), "disk"));
    QVERIFY(Fixture::write(machine.path("home/.local/share/xemu/xemu/xemu.toml"),
                           "[general]\nhdd_path = 'no'\n[sys.files]\nhdd_path = '"
                           + QFile::encodeName(machine.path("disk.qcow2")) + "'\n"));
    QVERIFY(firmwareState(disk, native, machine.host).present);

    // Flatpak keeps its own copy of every folder.
    const Installation flatpak = installed(Source::Flatpak, "/usr/bin/flatpak", "dev.eden_emu.eden");
    QCOMPARE(resolve(definition("eden")->firmware.first().location, flatpak, machine.host),
             machine.path("home/.var/app/dev.eden_emu.eden/data/eden/keys/prod.keys"));
}

void EmulatorTests::releaseMetadata()
{
    const Release& release = definition("mgba")->method(Source::Upstream)->release;
    Network network;
    network.release(mgbaRepository, "0.11.0", "2026-01-01T00:00:00Z", "mGBA-0.11.0-appimage-x64.appimage", program);
    const QByteArray json = network.answers.value(releaseUrl(release).toString()).body;
    const ReleaseInfo info = parseRelease(json, release);
    QVERIFY2(info.error.isEmpty(), qPrintable(info.error));
    QCOMPARE(info.version, QString("0.11.0"));

    const auto changed = [&json, &release](const QByteArray& from, const QByteArray& to) {
        QByteArray copy = json;
        return parseRelease(copy.replace(from, to), release).error;
    };
    QVERIFY(changed("sha256:", "md5:").contains("checksum"));
    QVERIFY(changed("appimage-x64", "appimage-arm64").contains("no build"));
    QVERIFY(!changed("https://github.com", "http://github.com").isEmpty());
    QVERIFY(!changed("https://github.com", "https://example.com").isEmpty());
    QVERIFY(!parseRelease("oops", release).error.isEmpty());
}

void EmulatorTests::officialInstallUpdateAndRemove()
{
    Machine machine("debian");
    Network network;
    network.release(mgbaRepository, "0.11.0", "2026-01-01T00:00:00Z", "mGBA-0.11.0-appimage-x64.appimage", program);
    Manager manager(machine.host, settings(machine), nullptr, &network);
    Emulator* mgba = manager.emulator("mgba");
    QCOMPARE(mgba->status(), QString("missing"));
    QSignalSpy settled(&manager, &Manager::settled);

    // User files that belong to the emulator, not to Retro.
    const QString config = machine.path("home/.config/mgba/config.ini");
    QVERIFY(Fixture::write(config, "mine"));

    run(manager, "install", "mgba");
    QVERIFY(mgba->busy());
    QTRY_VERIFY(idle(manager));
    QVERIFY2(mgba->status() == "installed", qPrintable(mgba->detail()));
    QCOMPARE(mgba->installedVersion(), QString("0.11.0"));
    QCOMPARE(mgba->source(), QString("Official release"));
    QCOMPARE(settled.count(), 1);
    QVERIFY(settled.first().at(1).toBool());
    const QString executable = mgba->installation().program;
    QVERIFY(QFileInfo(executable).isExecutable());
    QCOMPARE(Fixture::read(executable), program);

    // A save beside the program, as an emulator in portable mode does.
    const QString save = Payload::app(machine.host.store, "mgba") + "/saves/game.sav";
    QVERIFY(Fixture::write(save, "progress"));

    network.release(mgbaRepository, "0.12.0", "2026-06-01T00:00:00Z", "mGBA-0.12.0-appimage-x64.appimage",
                    program + "# new\n");
    manager.checkForUpdates();
    QTRY_COMPARE(mgba->status(), QString("updateAvailable"));
    QCOMPARE(mgba->latestVersion(), QString("0.12.0"));
    run(manager, "update", "mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->installedVersion(), QString("0.12.0"));
    QCOMPARE(mgba->status(), QString("installed"));
    QCOMPARE(Fixture::read(save), QByteArray("progress"));
    QCOMPARE(Fixture::read(config), QByteArray("mine"));
    QVERIFY(!QFileInfo::exists(Payload::root(machine.host.store, "mgba") + "/previous"));

    QVERIFY(manager.plan("uninstall", "mgba").value("confirm").toBool());
    run(manager, "uninstall", "mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("missing"));
    QVERIFY(!QFileInfo::exists(executable));
    QCOMPARE(Fixture::read(save), QByteArray("progress"));
    QCOMPARE(Fixture::read(config), QByteArray("mine"));

    // Installing again picks the kept files up.
    run(manager, "install", "mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("installed"));
    QCOMPARE(Fixture::read(save), QByteArray("progress"));
}

void EmulatorTests::failedInstallIsCleanedUpAndRetried()
{
    Machine machine("debian");
    Network network;
    const QString asset = "mGBA-0.11.0-appimage-x64.appimage";
    network.release(mgbaRepository, "0.11.0", "2026-01-01T00:00:00Z", asset, program, "something else");
    Manager manager(machine.host, settings(machine), nullptr, &network);
    Emulator* mgba = manager.emulator("mgba");

    run(manager, "install", "mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("failed"));
    QVERIFY2(mgba->detail().contains("checksum"), qPrintable(mgba->detail()));
    QVERIFY(!mgba->installed());
    QVERIFY(!QFileInfo::exists(Payload::root(machine.host.store, "mgba")));

    network.answers.clear();
    manager.retry("mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("failed"));

    network.release(mgbaRepository, "0.11.0", "2026-01-01T00:00:00Z", asset, program);
    manager.retry("mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("installed"));
    QVERIFY(mgba->detail().isEmpty());
}

void EmulatorTests::cancelsDownloads()
{
    Machine machine("debian");
    QVERIFY(machine.program("flatpak"));
    Network network;
    const QString asset = "mGBA-0.11.0-appimage-x64.appimage";
    network.release(mgbaRepository, "0.11.0", "2026-01-01T00:00:00Z", asset, QByteArray(1000, 'x'));
    auto& file = network.answers["https://github.com/mgba-emu/mgba/releases/download/0.11.0/" + asset];
    file.body.truncate(400);
    file.stall = true;
    Manager manager(machine.host, settings(machine), nullptr, &network);
    Emulator* mgba = manager.emulator("mgba");
    Emulator* waiting = manager.emulator("sameboy");
    run(manager, "install", "mgba");
    run(manager, "install", "sameboy");
    QCOMPARE(waiting->status(), QString("queued"));
    QTRY_COMPARE(mgba->progress(), 0.4);
    QCOMPARE(mgba->status(), QString("downloading"));
    QVERIFY(mgba->detail().contains("MB"));

    manager.cancel("sameboy");
    QCOMPARE(waiting->status(), QString("missing"));
    QVERIFY(mgba->canCancel());
    manager.cancel("mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("missing"));
    QVERIFY(!QFileInfo::exists(Payload::root(machine.host.store, "mgba")));
    QVERIFY(machine.log().isEmpty());

    // Quitting halfway leaves nothing behind either.
    {
        Manager quitting(machine.host, settings(machine), nullptr, &network);
        run(quitting, "install", "mgba");
        QTRY_COMPARE(quitting.emulator("mgba")->progress(), 0.4);
    }
    QVERIFY(!QFileInfo::exists(Payload::root(machine.host.store, "mgba")));
}

void EmulatorTests::quittingLetsPacmanFinish()
{
    Machine machine;
    QVERIFY(machine.addPacman());
    const QByteArray done = QFile::encodeName(machine.path("done"));
    QVERIFY(machine.program("pacman", "sleep 0.5; echo output; echo more; touch '" + done + "'\n"));
    Network network;
    {
        Manager manager(machine.host, settings(machine), nullptr, &network);
        run(manager, "install", "mgba");
        QVERIFY(!manager.emulator("mgba")->canCancel());
    }
    QVERIFY(QFileInfo::exists(machine.path("done")));
}

void EmulatorTests::failedUpdateKeepsTheOldVersion()
{
    Machine machine("debian");
    Network network;
    network.release(mgbaRepository, "0.11.0", "2026-01-01T00:00:00Z", "mGBA-0.11.0-appimage-x64.appimage", program);
    Manager manager(machine.host, settings(machine), nullptr, &network);
    Emulator* mgba = manager.emulator("mgba");
    run(manager, "install", "mgba");
    QTRY_VERIFY(idle(manager));

    network.release(mgbaRepository, "0.12.0", "2026-06-01T00:00:00Z", "mGBA-0.12.0-appimage-x64.appimage",
                    "damaged", "intact");
    manager.checkForUpdates();
    QTRY_COMPARE(mgba->status(), QString("updateAvailable"));
    run(manager, "update", "mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("failed"));
    QCOMPARE(mgba->installedVersion(), QString("0.11.0"));
    QCOMPARE(Fixture::read(mgba->installation().program), program);
}

void EmulatorTests::interruptedUpdateRecovers()
{
    // Retro stopped after setting the old version aside.
    Machine machine;
    QString error;
    const QString store = machine.host.store;
    const QString staged = machine.path("staged");
    QVERIFY(Fixture::write(staged + "/mgba.AppImage", program));
    Payload::Receipt receipt;
    receipt.version = "1";
    receipt.published = "2026";
    QVERIFY(QDir().mkpath(Payload::root(store, "mgba")));
    QVERIFY2(Payload::commit(store, "mgba", staged, "mgba.AppImage", receipt, error), qPrintable(error));
    const QString app = Payload::app(store, "mgba");
    const QString previous = Payload::root(store, "mgba") + "/previous";
    QVERIFY(QDir().rename(app, previous));
    QVERIFY(!locate(*definition("mgba"), machine.host));
    Payload::recover(store, "mgba");
    QVERIFY(locate(*definition("mgba"), machine.host));
    QVERIFY(!QFileInfo::exists(previous));

    // A receipt cannot point outside its folder.
    QVERIFY(Fixture::write(app + "/.retro.json", R"({"program":"../../../../bin/sh","files":["../../x"]})"));
    QVERIFY(!Payload::read(store, "mgba").valid());
}

void EmulatorTests::unpacksArchives()
{
    const QString bsdtar = QStandardPaths::findExecutable("bsdtar");
    if (bsdtar.isEmpty())
        QSKIP("bsdtar is not installed");
    Machine machine("debian");
    QVERIFY(QFile::link(bsdtar, machine.path("bin/bsdtar")));
    QVERIFY(Fixture::write(machine.path("zip/Mesen"), program));
    QCOMPARE(QProcess::execute(bsdtar, { "-a", "-cf", machine.path("m.zip"), "-C", machine.path("zip"), "Mesen" }), 0);
    Network network;
    network.release("nesdev-org/MesenCE", "2.2.1", "2026-01-01T00:00:00Z", "Mesen_2.2.1_Linux_x64.zip",
                    Fixture::read(machine.path("m.zip")));
    Manager manager(machine.host, settings(machine), nullptr, &network);
    run(manager, "install", "mesen");
    QTRY_VERIFY(idle(manager));
    QVERIFY2(manager.emulator("mesen")->installed(), qPrintable(manager.emulator("mesen")->detail()));
    QVERIFY(QFileInfo(manager.emulator("mesen")->installation().program).isExecutable());
}

void EmulatorTests::packagesShareOnePermission()
{
    Machine machine;
    QVERIFY(machine.addPacman());
    Network network;
    Manager manager(machine.host, settings(machine), nullptr, &network);
    manager.setRequired({ "mgba", "ppsspp", "snes9x" });
    run(manager, "required");
    QTRY_VERIFY(idle(manager));
    QTRY_COMPARE(manager.emulator("mgba")->source(), QString("Arch package"));
    QVERIFY(manager.emulator("snes9x")->installed());
    QCOMPARE(machine.log().count("pkexec "), 1);
    QVERIFY(machine.log().contains("snes9x-gtk mgba-qt ppsspp"));
    // The stand-in package has no PPSSPPSDL, which has to be noticed.
    QCOMPARE(manager.emulator("ppsspp")->status(), QString("failed"));
    QVERIFY(!manager.emulator("mgba")->canCancel());

    QTRY_VERIFY(manager.emulator("mgba")->canUninstall());
    run(manager, "uninstall", "mgba");
    QTRY_VERIFY(idle(manager));
    QVERIFY(!manager.emulator("mgba")->installed());
    QVERIFY(machine.log().contains("-Rs --noconfirm -- mgba-qt"));
}

void EmulatorTests::permissionAndCommandFailures()
{
    QVERIFY(explainFailure("/usr/bin/pkexec", 126, {}).contains("Permission was not given"));
    QVERIFY(explainFailure("/usr/bin/pkexec", 127, {}).contains("polkit"));
    QVERIFY(explainFailure("/usr/bin/pkexec", 1, "error: failed to init transaction (unable to lock database)")
                .contains("Another package manager"));
    QCOMPARE(explainFailure("/usr/bin/flatpak", 1, "Working\nerror: No remote\n"),
             QString("flatpak failed: error: No remote"));

    Machine machine;
    QVERIFY(machine.addPacman());
    QVERIFY(Fixture::write(machine.path("fail"), "x"));
    Network network;
    Manager manager(machine.host, settings(machine), nullptr, &network);
    run(manager, "install", "mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(manager.emulator("mgba")->status(), QString("failed"));
    QVERIFY(manager.emulator("mgba")->detail().contains("pacman -Syu"));
    QVERIFY(QFile::remove(machine.path("fail")));
    manager.retry("mgba");
    QTRY_VERIFY(idle(manager));
    QVERIFY(manager.emulator("mgba")->installed());
}

void EmulatorTests::neverTouchesRunningOrForeignInstallations()
{
    Machine machine;
    // Put there by hand: usable, but not Retro's to change.
    QVERIFY(machine.program("mgba-qt"));
    Network network;
    {
        Manager manager(machine.host, settings(machine), nullptr, &network);
        QCOMPARE(manager.emulator("mgba")->status(), QString("installed"));
        QVERIFY(!manager.emulator("mgba")->canUninstall());
        QVERIFY(manager.plan("uninstall", "mgba").value("button").toString().isEmpty());
        QVERIFY(manager.plan("install", "mgba").value("button").toString().isEmpty());
    }
    QVERIFY(QFile::remove(machine.path("bin/mgba-qt")));

    machine.host.distro = "debian";
    network.release(mgbaRepository, "0.11.0", "2026-01-01T00:00:00Z", "mGBA-0.11.0-appimage-x64.appimage", program);
    Manager manager(machine.host, settings(machine), nullptr, &network);
    Emulator* mgba = manager.emulator("mgba");
    run(manager, "install", "mgba");
    QTRY_VERIFY(idle(manager));
    QVERIFY(mgba->installed());

    // An AppImage runs from a mount and names itself in the environment.
    QVERIFY(Fixture::write(machine.path("proc/4242/environ"),
                           QByteArray("A=1") + '\0' + "APPIMAGE=" + QFile::encodeName(mgba->installation().program) + '\0'));
    QVERIFY(isRunning(mgba->installation(), machine.host));
    run(manager, "uninstall", "mgba");
    QTRY_VERIFY(idle(manager));
    QCOMPARE(mgba->status(), QString("failed"));
    QVERIFY(mgba->detail().contains("running"));
    QVERIFY(mgba->installed());

    QVERIFY(QFile::remove(machine.path("proc/4242/environ")));
    manager.retry("mgba");
    QTRY_VERIFY(idle(manager));
    QVERIFY(!mgba->installed());
}

void EmulatorTests::updateChecks()
{
    Machine machine;
    QVERIFY(machine.addPacman());
    QVERIFY(machine.program("mgba-qt"));
    QVERIFY(machine.program("xemu-bin"));
    QVERIFY(QFile::rename(machine.path("bin/xemu-bin"), machine.path("bin/xemu")));
    Network network;
    network.answers["https://archlinux.org/packages/search/json/"] = {
        R"({"results":[{"repo":"extra","epoch":0,"pkgver":"2.0","pkgrel":"1"}]})" };
    {
        Manager manager(machine.host, settings(machine), nullptr, &network);
        // Turned off, nothing is asked.
        manager.setAutoCheck(false);
        manager.begin();
        QTRY_COMPARE(manager.emulator("mgba")->source(), QString("Arch package"));
        QTest::qWait(50);
        QVERIFY(network.requests.isEmpty());

        manager.setAutoCheck(true);
        manager.begin();
        QTRY_COMPARE(manager.emulator("mgba")->status(), QString("updateAvailable"));
        QTRY_VERIFY(!manager.checking());
        // Only what is installed, and only over https.
        QVERIFY(network.requests.size() <= 2);
        for (const QUrl& url : std::as_const(network.requests))
            QCOMPARE(url.scheme(), QString("https"));

        // Arch packages are explained, not updated one by one.
        const QVariantMap plan = manager.plan("update", "mgba");
        QVERIFY(plan.value("button").toString().isEmpty());
        QVERIFY(plan.value("body").toString().contains("pacman -Syu"));
        manager.run(plan);
        QVERIFY(idle(manager));
        QVERIFY(!machine.log().contains("-S "));
    }
}

void EmulatorTests::settingsPersist()
{
    Machine machine;
    Network network;
    {
        Manager manager(machine.host, settings(machine), nullptr, &network);
        QVERIFY(manager.autoCheck() && manager.fullscreen());
        manager.setAutoCheck(false);
        manager.setFullscreen(false);
    }
    const Manager manager(machine.host, settings(machine), nullptr, &network);
    QVERIFY(!manager.autoCheck() && !manager.fullscreen());
}

void EmulatorTests::firmwareImport()
{
    Machine machine;
    QVERIFY(machine.program("duckstation-qt"));
    QVERIFY(machine.program("rpcs3", "echo \"rpcs3 $*\" >> " + QFile::encodeName(machine.path("log")) + "\n"));
    Network network;
    Manager manager(machine.host, settings(machine), nullptr, &network);
    Emulator* duckstation = manager.emulator("duckstation");
    QVERIFY(duckstation->firmwareMissing());
    QCOMPARE(duckstation->firmwareStatus(), QString("Missing"));

    const QString bios = machine.path("my bios.bin");
    QVERIFY(Fixture::write(bios, "too small"));
    QVERIFY(!manager.importFirmware("duckstation", 0, QUrl::fromLocalFile(bios)));
    QVERIFY(Fixture::write(bios, QByteArray(0x80000, 'x')));
    QVERIFY(manager.importFirmware("duckstation", 0, QUrl::fromLocalFile(bios)));
    QCOMPARE(duckstation->firmwareStatus(), QString("Ready"));
    QVERIFY(QFileInfo::exists(bios));

    // RPCS3 installs its own system software from the file.
    const QString update = machine.path("PS3UPDAT.PUP");
    QVERIFY(Fixture::write(update, "x"));
    QVERIFY(manager.importFirmware("rpcs3", 0, QUrl::fromLocalFile(update)));
    QTRY_VERIFY(machine.log().contains("rpcs3 --installfw " + QFile::encodeName(update)));
}

void EmulatorTests::firmwareImportKeepsExistingFiles()
{
    Machine machine;
    QVERIFY(machine.program("eden"));
    const QString keys = machine.path("home/.local/share/eden/keys/prod.keys");
    QVERIFY(Fixture::write(keys, "mine"));
    QVERIFY(Fixture::write(machine.path("other.keys"), "other"));
    Network network;
    Manager manager(machine.host, settings(machine), nullptr, &network);
    QVERIFY(!manager.importFirmware("eden", 0, QUrl::fromLocalFile(machine.path("other.keys"))));
    QCOMPARE(Fixture::read(keys), QByteArray("mine"));
}

QTEST_GUILESS_MAIN(EmulatorTests)
#include "emulator_tests.moc"
