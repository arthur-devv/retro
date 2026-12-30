#include "Api.h"
#include "EmulatorFixture.h"
#include "Keys.h"
#include "Catalogue.h"
#include "Covers.h"
#include "Library.h"
#include "Game.h"
#include "Frontend.h"
#include "Memory.h"
#include "Storage.h"

#include <QPointingDevice>
#include <QDir>
#include <QFile>
#include <QRegularExpression>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlComponent>
#include <QScopedPointer>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTemporaryDir>
#include <QSignalSpy>
#include <QTest>

// The part of Api the emulator page uses, around a pretend computer.
class PageApi : public QObject {
    Q_OBJECT
    Q_PROPERTY(QObject* emulators MEMBER emulators CONSTANT)
    Q_PROPERTY(QObject* keys MEMBER keys CONSTANT)
    Q_PROPERTY(QObject* storage MEMBER storage CONSTANT)
    Q_PROPERTY(QString home MEMBER home CONSTANT)
public:
    QObject* emulators = nullptr;
    QObject* keys = nullptr;
    QObject* storage = nullptr;
    QString home;
};

class UiTests : public QObject {
    Q_OBJECT

private slots:
    void initTestCase();
    void shelfNavigation();
    void legacyCoverBackend();
    void coverThumbnails();
    void posterThumbnails();
    void largeLibrary();
    void staysOpenWhilePlaying();
    void cancelsTheOpenGame();
    void recentlyAddedSort();
    void statusOnTheGamePage();
    void emulatorManagerStates();
    void missingEmulatorPrompt();
    void packagePrompt();
    void storagePage();
    void storageProgramFails();

private:
    QTemporaryDir m_home;
};

// The interface looks for emulators as soon as it starts. Give it an
// empty computer rather than the one the tests run on.
static QQuickItem* visibleText(QQuickItem* item, const QString& text)
{
    if (!item->isVisible())
        return nullptr;
    if (item->property("text").toString() == text)
        return item;
    for (auto* child : item->childItems()) {
        if (auto* match = visibleText(child, text))
            return match;
    }
    return nullptr;
}

void UiTests::initTestCase()
{
    QVERIFY(m_home.isValid());
    qputenv("HOME", QFile::encodeName(m_home.path()));
    qputenv("XDG_CONFIG_HOME", QFile::encodeName(m_home.filePath("config")));
    qputenv("XDG_DATA_HOME", QFile::encodeName(m_home.filePath("data")));
    qputenv("PATH", QFile::encodeName(m_home.filePath("bin")));
}

static bool hasCover(QQuickItem* item, const QString& path)
{
    if (!item->isVisible())
        return false;
    if (QUrl(item->property("art").toString()).toLocalFile() == path
        && item->property("status").toInt() == 1) // Image.Ready
        return true;
    for (auto* child : item->childItems())
        if (hasCover(child, path))
            return true;
    return false;
}

void UiTests::coverThumbnails()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    const auto id = [](const QString& url) {
        return QString::fromLatin1(QUrl::toPercentEncoding(url));
    };
    const QString path = dir.filePath("Pok\u00e9mon #1 50%.png");
    const QString url = QUrl::fromLocalFile(path).toString(QUrl::FullyEncoded);
    QImage art(600, 300, QImage::Format_RGB32);
    art.fill(Qt::red);
    QVERIFY(art.save(path));

    Thumbnails thumbnails;
    QCOMPARE(thumbnails.load(id(url), QSize(200, 0)).size(), QSize(200, 100));
    QCOMPARE(thumbnails.load(id(url), QSize(200, 50)).size(), QSize(100, 50));
    QCOMPARE(thumbnails.load(id(url), QSize(2000, 0)).size(), QSize(600, 300));

    // A cover replaced on disk is not answered from memory.
    art.fill(Qt::green);
    QVERIFY(art.save(path));
    QCOMPARE(thumbnails.load(id(url + "?v=2"), QSize(200, 0)).pixelColor(5, 5), QColor(Qt::green));

    QFile fake(dir.filePath("fake.png"));
    QVERIFY(fake.open(QIODevice::WriteOnly) && fake.write("<svg/>") > 0);
    fake.close();
    for (const QString& bad : { QString("https://example.invalid/a.png"), QString("file://host/a.png"),
                                QUrl::fromLocalFile(fake.fileName()).toString(), QString() })
        QVERIFY(thumbnails.load(id(bad), QSize(200, 0)).isNull());

    // Through QML: a tile stays plain while loading, and says so when
    // there is nothing to show.
    QQmlEngine engine;
    addCoverProvider(engine);
    QQmlComponent component(&engine);
    component.setData("CoverArt { width: 40; height: 40 }",
                      QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/ui/CoverTest.qml")));
    QScopedPointer<QObject> cover(component.create());
    QVERIFY2(cover, qPrintable(component.errorString()));
    QVERIFY(cover->property("missing").toBool());
    cover->setProperty("art", url);
    QVERIFY(!cover->property("missing").toBool());
    QTRY_COMPARE(cover->property("status").toInt(), 1);
    QTest::ignoreMessage(QtWarningMsg, QRegularExpression("Could not read the cover"));
    cover->setProperty("art", QUrl::fromLocalFile(dir.filePath("gone.png")).toString());
    QTRY_VERIFY(cover->property("missing").toBool());
}

void UiTests::posterThumbnails()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    const auto load = [&](const QString& name, int width) {
        const QString url = "poster:" + QUrl::fromLocalFile(dir.filePath(name)).toString(QUrl::FullyEncoded);
        Thumbnails thumbnails;
        return thumbnails.load(QString::fromLatin1(QUrl::toPercentEncoding(url)), QSize(width, 0));
    };
    // Red with a blue border, so that a crop and a stretch both show.
    const auto save = [&](const QString& name, QSize size, const char* format = nullptr) {
        QImage art(size, QImage::Format_RGB32);
        art.fill(Qt::blue);
        const int edge = size.width() / 10;
        for (int y = edge; y < size.height() - edge; ++y)
            for (int x = edge; x < size.width() - edge; ++x)
                art.setPixelColor(x, y, Qt::red);
        return art.save(dir.filePath(name), format);
    };
    const auto near = [](QColor a, QColor b) {
        return qAbs(a.red() - b.red()) < 24 && qAbs(a.green() - b.green()) < 24
            && qAbs(a.blue() - b.blue()) < 24;
    };

    // A box scan fills the cover, whichever way it is slightly off.
    QVERIFY(save("box.png", { 700, 1000 }));
    QImage poster = load("box.png", 200);
    QCOMPARE(poster.size(), QSize(200, 300));
    QCOMPARE(poster.pixelColor(0, 0).alpha(), 0);           // rounded
    QVERIFY(near(poster.pixelColor(100, 4), Qt::blue));
    QVERIFY(near(poster.pixelColor(100, 150), Qt::red));

    // A square one is shown whole and keeps its shape.
    QVERIFY(save("square.png", { 500, 500 }));
    poster = load("square.png", 200);
    QCOMPARE(poster.size(), QSize(200, 300));
    int first = -1, last = -1;
    for (int y = 0; y < 300; ++y)
        if (near(poster.pixelColor(100, y), Qt::red)) {
            first = first < 0 ? y : first;
            last = y;
        }
    int left = -1, right = -1;
    for (int x = 0; x < 200; ++x)
        if (near(poster.pixelColor(x, 150), Qt::red)) {
            left = left < 0 ? x : left;
            right = x;
        }
    QVERIFY(right > left && qAbs((last - first) - (right - left)) <= 3);
    QCOMPARE(poster.pixelColor(100, 10).alpha(), 255);      // the backdrop reaches the edge

    QVERIFY(save("wide.jpg", { 900, 600 }));
    QCOMPARE(load("wide.jpg", 160).size(), QSize(160, 240));
    // A small picture is still a full cover, and a misnamed scan is read.
    QVERIFY(save("small.png", { 20, 30 }));
    QCOMPARE(load("small.png", 200).size(), QSize(200, 300));
    QVERIFY(save("scan.png", { 200, 300 }, "JPEG"));
    QCOMPARE(load("scan.png", 200).size(), QSize(200, 300));
    QVERIFY(load("gone.png", 200).isNull());

    // The wash of colour behind a game's page is small and has no holes.
    Thumbnails thumbnails;
    const QString wash = "backdrop:" + QUrl::fromLocalFile(dir.filePath("scan.png")).toString(QUrl::FullyEncoded);
    const QImage backdrop = thumbnails.load(QString::fromLatin1(QUrl::toPercentEncoding(wash)), {});
    QCOMPARE(backdrop.size(), QSize(192, 80));
    QVERIFY(!backdrop.hasAlphaChannel());

    // Every icon the interface names exists.
    Icons icons;
    QDir ui(QStringLiteral(RETRO_TEST_QML_DIR "/ui"));
    QStringList files = ui.entryList({ "*.qml" });
    files << "../Shell.qml";
    const QRegularExpression named(R"re((?:name|icon|"icon"): (?:[^"\n]*\? )?"([a-z]+)"(?: : "([a-z]+)")?)re");
    int found = 0;
    for (const QString& name : files) {
        QFile source(ui.filePath(name));
        QVERIFY(source.open(QIODevice::ReadOnly));
        const QString text = QString::fromUtf8(source.readAll());
        for (auto it = named.globalMatch(text); it.hasNext();) {
            const auto match = it.next();
            for (int i = 1; i <= match.lastCapturedIndex(); ++i) {
                QSize size;
                const QImage icon = icons.requestImage(match.captured(i) + "/ff8800", &size, { 32, 32 });
                QVERIFY2(icon.size() == QSize(32, 32), qPrintable(name + ": " + match.captured(i)));
                ++found;
            }
        }
    }
    QVERIFY(found >= 20);
    QVERIFY(icons.requestImage("nothing/ff8800", nullptr, { 32, 32 }).isNull());
}

static QQuickItem* visibleGrid(QQuickItem* item)
{
    if (!item->isVisible())
        return nullptr;
    if (item->inherits("QQuickGridView"))
        return item;
    for (auto* child : item->childItems())
        if (auto* found = visibleGrid(child))
            return found;
    return nullptr;
}

void UiTests::largeLibrary()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    QJsonArray games;
    for (int i = 0; i < 4000; ++i)
        games.append(QJsonObject{ { "id", QString::number(i) }, { "collection", "demo" },
                                  { "title", QStringLiteral("Game %1").arg(i, 4, 10, QLatin1Char('0')) } });
    QFile file(dir.filePath("library.json"));
    QVERIFY(file.open(QIODevice::WriteOnly));
    file.write(QJsonDocument(QJsonObject{
        { "collections", QJsonArray{ QJsonObject{ { "shortname", "demo" }, { "name", "Demo" } } } },
        { "games", games } }).toJson());
    file.close();

    Api api(file.fileName(), dir.filePath("config"), {}, false);
    registerRetroTypes();
    QStringList errors;
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.rootContext()->setContextProperty("screenshotPath", QString());
    engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
    QVERIFY2(!engine.rootObjects().isEmpty(), qPrintable(errors.join('\n')));
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    window->resize(1600, 900);
    QVERIFY(QTest::qWaitForWindowActive(window));
    auto* shell = window->contentItem()->childItems().value(0);
    QTest::keyClick(window, Qt::Key_E);
    QQuickItem* grid = nullptr;
    QTRY_VERIFY((grid = visibleGrid(shell)));
    QTRY_COMPARE(grid->property("count").toInt(), 4000);

    const auto number = [&](const char* name) { return grid->property(name).toReal(); };
    // The selected cover, wholly in view, and still showing its own game.
    const auto currentInView = [&] {
        auto* item = grid->property("currentItem").value<QQuickItem*>();
        if (!item || !visibleText(item, QStringLiteral("Game %1").arg(int(number("currentIndex")), 4, 10, QLatin1Char('0'))))
            return false;
        return item->y() >= number("contentY") - 1
            && item->y() + item->height() <= number("contentY") + grid->height() + 1;
    };
    const auto delegates = [&] {
        return grid->property("contentItem").value<QQuickItem*>()->childItems().size();
    };
    // Four whole rows, at any window size.
    for (const QSize& size : { QSize(2500, 1360), QSize(1280, 720), QSize(1600, 900) }) {
        window->resize(size);
        QTRY_COMPARE(int(shell->height()), size.height());
        QTRY_COMPARE(int((grid->height() - number("topMargin")) / number("cellHeight")), 4);
        QVERIFY(number("tileW") * 1.5 + number("gap") <= number("cellHeight") + 1);
        QVERIFY(number("cellHeight") < number("tileW") * 1.5 + 2.5 * number("gap"));
    }

    const int columns = int(number("columns"));
    for (int i = 0; i < 12; ++i)
        QTest::keyClick(window, Qt::Key_Down);
    QCOMPARE(int(number("currentIndex")), 12 * columns);
    QTRY_VERIFY(currentInView());
    for (int i = 0; i < 30; ++i) {
        QTest::keyClick(window, Qt::Key_PageDown);
        QTest::qWait(15);
    }
    QTRY_VERIFY(currentInView());
    QVERIFY(delegates() < 30 * columns);
    QTest::keyClick(window, Qt::Key_End);
    QTRY_VERIFY(currentInView());
    QCOMPARE(int(number("currentIndex")), 3999);
    QTest::keyClick(window, Qt::Key_Home);
    QTRY_VERIFY(currentInView());

    // A notch of the wheel is four rows, and notches add up while it moves.
    const auto rowsDown = [&] {
        return (number("contentY") - number("originY") + number("topMargin")) / number("cellHeight");
    };
    // As Wayland sends it: a mouse there can count as a touchpad, and each
    // notch of its wheel comes with a few pixels as well.
    const QPointingDevice wayland(QStringLiteral("wheel"), 77, QInputDevice::DeviceType::TouchPad,
                                  QPointingDevice::PointerType::Finger,
                                  QInputDevice::Capability::Position | QInputDevice::Capability::Scroll, 1, 3);
    const QPointingDevice* device = &wayland;
    ulong clock = 1000000;
    const auto wheel = [&](int notches) {
        const QPointF at = grid->mapToScene(QPointF(200, 200));
        const int way = notches > 0 ? -1 : 1;
        for (int i = 0; i < qAbs(notches); ++i) {
            QWheelEvent event(at, window->mapToGlobal(at), QPoint(0, 15 * way), QPoint(0, 120 * way),
                              Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false,
                              Qt::MouseEventNotSynthesized, device);
            event.setTimestamp(clock += 10);
            QCoreApplication::sendEvent(window, &event);
        }
    };
    QTRY_COMPARE(rowsDown(), 0.0);
    wheel(1);
    QTRY_COMPARE(rowsDown(), 4.0);
    wheel(7);
    QTRY_COMPARE(rowsDown(), 32.0);
    QVERIFY(delegates() < 30 * columns);
    device = QPointingDevice::primaryPointingDevice();
    wheel(-20);
    QTRY_COMPARE(rowsDown(), 0.0);
    // A key pressed on the way takes over, and is not dragged back.
    wheel(30);
    QTest::keyClick(window, Qt::Key_Home);
    QTest::keyClick(window, Qt::Key_End);
    QTRY_VERIFY(currentInView());
    QTest::qWait(300);
    QVERIFY(currentInView());
    QTest::keyClick(window, Qt::Key_Home);
    QTRY_COMPARE(rowsDown(), 0.0);

    // Pointing at a row that is cut off selects from it without moving it.
    QTest::qWait(200);
    // The first row does not have to be at zero after a jump.
    grid->setProperty("contentY", number("originY") + number("cellHeight") / 2);
    QTest::qWait(50);
    const qreal before = number("contentY");
    const QPoint top = grid->mapToScene(QPointF(number("cellWidth") * 2.5, 12)).toPoint();
    QTest::mouseMove(window, top);
    QTest::mouseMove(window, top + QPoint(3, 0));
    QTRY_COMPARE(int(number("currentIndex")), 2);
    QTest::qWait(200);
    QCOMPARE(number("contentY"), before);
    // Keys take over from a pointer that is only lying there.
    for (int i = 0; i < 6; ++i)
        QTest::keyClick(window, Qt::Key_Down);
    QCOMPARE(int(number("currentIndex")), 2 + 6 * columns);
    QTRY_VERIFY(currentInView());

    // The size setting changes the columns, holds your place and is kept.
    QTest::keyClick(window, Qt::Key_Plus);
    QTest::keyClick(window, Qt::Key_Plus);
    QTest::keyClick(window, Qt::Key_Plus);
    QTRY_VERIFY(number("columns") < columns);
    QCOMPARE(shell->property("coverSize").toInt(), 4);
    QTRY_VERIFY(currentInView());
    for (int i = 0; i < 6; ++i)
        QTest::keyClick(window, Qt::Key_Minus);
    QTRY_VERIFY(number("columns") > columns);
    QCOMPARE(shell->property("coverSize").toInt(), 0);
    QTRY_VERIFY(currentInView());
    QCOMPARE(qobject_cast<Memory*>(api.memoryObject())->get("coverSize").toInt(), 0);
    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

void UiTests::legacyCoverBackend()
{
    QQmlEngine engine;
    QQmlComponent component(&engine);
    component.setData(R"(
        import QtQuick
        Item {
            id: wrapper
            property QtObject api: QtObject {
                property QtObject covers: QtObject {
                    signal changed()
                    signal failed(var game, string reason)
                }
            }
            CoverStore { id: store }
            property string shown: store.urlFor({id: "one"}) || "original"
            property bool editable: store.canEdit({id: "one"})
        }
    )", QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/ui/LegacyTest.qml")));
    QScopedPointer<QObject> wrapper(component.create());
    QVERIFY2(wrapper, qPrintable(component.errorString()));
    QCOMPARE(wrapper->property("shown").toString(), QString("original"));
    QVERIFY(!wrapper->property("editable").toBool());
}

void UiTests::shelfNavigation()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    const QByteArray exportData = R"json({
        "collections": [{"shortname": "demo", "name": "Demo console", "count": 2}],
        "games": [
            {"id": "first", "title": "Paper Comet", "collection": "demo", "assets":{"boxFront":"art #1.png"}},
            {"id": "second", "title": "Moss Circuit", "collection": "demo"}
        ]
    })json";
    const QByteArray catalogueData = R"json({
        "franchises": {
            "Comet series": [
                {"id": "owned", "name": "Paper Comet", "console": "demo", "kind": "game"},
                {"id": "missing", "name": "Paper Comet II", "console": "demo", "kind": "game"}
            ]
        }
    })json";
    const QString library = dir.filePath("library.json");
    const auto write = [](const QString& path, const QByteArray& data) {
        QFile file(path);
        return file.open(QIODevice::WriteOnly) && file.write(data) == data.size();
    };
    QVERIFY(write(library, exportData));
    QVERIFY(write(dir.filePath("catalogue.json"), catalogueData));

    const QString cover = dir.filePath("art #1.png");
    QImage art(40, 40, QImage::Format_RGB32);
    art.fill(Qt::blue);
    QVERIFY(art.save(cover));
    Api api(library, dir.filePath("config"), {}, false);
    registerRetroTypes();
    QStringList errors;
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.rootContext()->setContextProperty("screenshotPath", QString());
    engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
    QVERIFY2(!engine.rootObjects().isEmpty(), qPrintable(errors.join('\n')));
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    QVERIFY(window);
    window->resize(960, 540);
    QVERIFY(QTest::qWaitForWindowActive(window));
    auto* shell = window->contentItem()->childItems().value(0);
    QVERIFY(shell);
    QVERIFY(shell->property("onHome").toBool());
    QTRY_VERIFY(hasCover(shell, cover));
    auto* store = api.findChild<Covers*>();
    auto* game = api.library()->byId("first");
    QVERIFY(store && game);
    const QString overridePath = store->apply(game, QUrl::fromLocalFile(cover));
    QVERIFY(!overridePath.isEmpty());
    QTRY_VERIFY(hasCover(shell, overridePath));
    QVERIFY(store->reset(game));
    QTRY_VERIFY(hasCover(shell, cover));

    // Home must never toggle the hidden grid's current game.
    QTest::keyClick(window, Qt::Key_F);
    QVERIFY(!api.library()->byId("first")->favorite());
    QVERIFY(!api.library()->byId("second")->favorite());

    for (const char* label : {"Collections", "Missing Games", "Emulators"})
        QVERIFY(!visibleText(shell, label));
    // Use the controller's filter and previous-tab bindings to reach Settings.
    const auto openSettingsItem = [&](int fromEnd) {
        QTest::keyClick(window, Qt::Key_T);
        QTest::keyClick(window, Qt::Key_Q);
        QTRY_COMPARE(shell->property("picker").toString(), QString("settings"));
        const int sizeIndex = shell->property("coverSize").toInt();
        for (int i = 0; i < sizeIndex + fromEnd; ++i)
            QTest::keyClick(window, Qt::Key_Up);
        QTest::keyClick(window, Qt::Key_Return);
    };
    openSettingsItem(4);
    QTRY_COMPARE(shell->property("page").toString(), QString("collections"));
    // The catalogue above has no built date, so the subtitle must not
    // end with a dangling "catalogue built".
    QTRY_VERIFY(visibleText(shell, "1 series  ·  1 of 2 collected"));

    QTest::keyClick(window, Qt::Key_Return);
    QTRY_COMPARE(shell->property("page").toString(), QString("franchise"));
    // Its entries have no years either, so there is no "since 0".
    QTRY_VERIFY(visibleText(shell, "1 of 2 collected  ·  1 missing"));
    api.refreshLibrary();
    QTRY_VERIFY(!api.refreshing());
    QCOMPARE(shell->property("page").toString(), QString("franchise"));
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_COMPARE(shell->property("page").toString(), QString("collections"));
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(shell->property("page").toString().isEmpty());

    openSettingsItem(3);
    QTRY_COMPARE(shell->property("page").toString(), QString("missing"));
    auto* catalogue = api.findChild<Catalogue*>();
    QVERIFY(catalogue);
    QCOMPARE(catalogue->totalMissing(), 1);
    QTest::keyClick(window, Qt::Key_F);
    QTRY_COMPARE(catalogue->totalWishlisted(), 1);
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(shell->property("page").toString().isEmpty());
    api.refreshLibrary();
    QTRY_VERIFY(!api.refreshing());
    QCOMPARE(catalogue->totalWishlisted(), 1);

    QTest::keyClick(window, Qt::Key_E);
    QTRY_COMPARE(shell->property("collectionKey").toString(), QString("games"));
    QTRY_VERIFY(hasCover(shell, cover));
    QTest::keyClick(window, Qt::Key_F);
    QTRY_VERIFY(api.library()->byId("second")->favorite());
    // Home and Library are the only two places, so E stops at Library.
    QTest::keyClick(window, Qt::Key_E);
    QCOMPARE(shell->property("collectionKey").toString(), QString("games"));
    api.refreshLibrary();
    QTRY_VERIFY(!api.refreshing());
    QCOMPARE(shell->property("collectionKey").toString(), QString("games"));
    QTest::keyClick(window, Qt::Key_F);
    QTRY_VERIFY(!api.library()->byId("second")->favorite());
    const auto clickText = [&](const char* text) {
        auto* item = visibleText(shell, text);
        if (!item)
            return false;
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                          item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint());
        return true;
    };
    QVERIFY(clickText("HOME"));
    QTRY_VERIFY(shell->property("onHome").toBool());
    QVERIFY(clickText("LIBRARY"));
    QTRY_COMPARE(shell->property("collectionKey").toString(), QString("games"));
    QTest::keyClick(window, Qt::Key_Q);
    QTRY_VERIFY(shell->property("onHome").toBool());
    openSettingsItem(2);
    QTRY_COMPARE(shell->property("page").toString(), QString("emulators"));
    QTest::keyClick(window, Qt::Key_Escape);
    openSettingsItem(1);
    QTRY_COMPARE(shell->property("page").toString(), QString("storage"));
    QVERIFY(visibleText(shell, "Storage"));
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(shell->property("page").toString().isEmpty());
    QTest::keyClick(window, Qt::Key_E);
    QTest::keyClick(window, Qt::Key_Slash);
    for (auto key : {Qt::Key_C, Qt::Key_O, Qt::Key_M})
        QTest::keyClick(window, key);
    GameFilterModel* shown = nullptr;
    for (auto* model : shell->findChildren<GameFilterModel*>()) {
        if (model->search().compare("com", Qt::CaseInsensitive) == 0)
            shown = model;
    }
    QVERIFY(shown);
    QTRY_COMPARE(shown->rowCount(), 1);
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_COMPARE(shown->rowCount(), 2);
    QTest::keyClick(window, Qt::Key_Escape);
    openSettingsItem(5); // More filters
    QTRY_VERIFY(shell->property("filtersOpen").toBool());
    QTest::keyClick(window, Qt::Key_Down);
    QTest::keyClick(window, Qt::Key_Return);
    QTest::keyClick(window, Qt::Key_F);
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(!shell->property("filtersOpen").toBool());

    // Focus must return to the shelf after leaving the panel.
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_VERIFY(shell->property("inDetail").toBool());
    api.refreshLibrary();
    QTRY_VERIFY(!api.refreshing());
    QVERIFY(shell->property("inDetail").toBool());
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(!shell->property("inDetail").toBool());

    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

void UiTests::staysOpenWhilePlaying()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    const auto write = [](const QString& path, const QByteArray& data) {
        QFile file(path);
        return file.open(QIODevice::WriteOnly) && file.write(data) == data.size();
    };
    const QString rom = dir.filePath("game.rom");
    QVERIFY(write(rom, "synthetic ROM"));
    QVERIFY(write(dir.filePath("library.json"), R"json({
        "collections": [{"shortname": "demo", "name": "Demo console", "count": 1}],
        "games": [{"id": "one", "title": "Aster", "collection": "demo", "file": ")json"
        + rom.toUtf8() + R"json("}]
    })json"));
    Api api(dir.filePath("library.json"), dir.filePath("config"), {}, false);
    // Plays until the file "stop" appears.
    Game* game = api.library()->byId("one");
    QVERIFY(game);
    const QString stop = dir.filePath("stop");
    game->setLaunchCommand({ "/bin/sh", "-c", "while [ ! -e \"$0\" ]; do /bin/sleep 0.05; done", stop });
    game->setBlocked({});
    QVERIFY(game->playable());

    registerRetroTypes();
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    engine.rootContext()->setContextProperty("api", &api);
    engine.rootContext()->setContextProperty("screenshotPath", QString());
    engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
    QVERIFY(!engine.rootObjects().isEmpty());
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    QVERIFY(window && QTest::qWaitForWindowActive(window));
    api.setWindow(window);
    QSignalSpy notices(&api, &Api::notice);
    QSignalSpy finished(&api, &Api::gameFinished);
    QSignalSpy failed(&api, &Api::launchFailed);
    QSignalSpy quit(&engine, &QQmlEngine::quit);

    game->launch();
    QTRY_COMPARE(notices.count(), 1);
    QCOMPARE(notices.last().at(0).toString(), QString("Started Aster"));
    QVERIFY(api.playing());
    QVERIFY(window->isVisible());
    game->launch();
    QCOMPARE(notices.count(), 2);
    QVERIFY(notices.last().at(0).toString().contains("Close the game"));

    // The end of a game leaves the window alone.
    QVERIFY(write(stop, "x"));
    QTRY_COMPARE(finished.count(), 1);
    QVERIFY(window->isVisible());
    QCOMPARE(quit.count(), 0);

    // Closing Retro lets the game finish first.
    QVERIFY(QFile::remove(stop));
    game->launch();
    QTRY_COMPARE(notices.count(), 3);
    window->close();
    QTRY_VERIFY(!window->isVisible());
    QTest::qWait(150);
    QVERIFY(api.playing());
    QCOMPARE(quit.count(), 0);
    QVERIFY(write(stop, "x"));
    QTRY_COMPARE(quit.count(), 1);
    QCOMPARE(finished.count(), 2);
    QCOMPARE(failed.count(), 0);
}

void UiTests::cancelsTheOpenGame()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    const auto write = [](const QString& path, const QByteArray& data) {
        QFile file(path);
        return file.open(QIODevice::WriteOnly) && file.write(data) == data.size();
    };
    const QString rom = dir.filePath("game.rom");
    QVERIFY(write(rom, "synthetic ROM"));
    QVERIFY(write(dir.filePath("library.json"), R"json({
        "collections": [{"shortname": "demo", "name": "Demo console", "count": 2}],
        "games": [{"id": "one", "title": "Aster", "collection": "demo", "file": ")json" + rom.toUtf8()
        + R"json("}, {"id": "two", "title": "Bramble", "collection": "demo", "file": ")json" + rom.toUtf8()
        + R"json("}]})json"));
    Api api(dir.filePath("library.json"), dir.filePath("config"), {}, false);
    Game* game = api.library()->byId("one");
    Game* other = api.library()->byId("two");
    QVERIFY(game && other);
    // The emulator is a child of the script, as it is behind Flatpak.
    const QString pidFile = dir.filePath("pid");
    game->setLaunchCommand({ "/bin/sh", "-c",
        "/bin/sleep 60 & echo $! > \"$0.new\"; /bin/mv \"$0.new\" \"$0\"; wait", pidFile });
    // This one does not close when asked.
    const QString ready = dir.filePath("ready");
    other->setLaunchCommand({ "/bin/sh", "-c",
        "trap '' TERM; : > \"$0\"; while :; do /bin/sleep 0.05; done", ready });
    game->setBlocked({});
    other->setBlocked({});

    registerRetroTypes();
    QStringList errors;
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.rootContext()->setContextProperty("screenshotPath", QString());
    engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
    QVERIFY2(!engine.rootObjects().isEmpty(), qPrintable(errors.join('\n')));
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    window->resize(1280, 720);
    QVERIFY(QTest::qWaitForWindowActive(window));
    auto* shell = window->contentItem()->childItems().value(0);
    QSignalSpy finished(&api, &Api::gameFinished);
    QSignalSpy failed(&api, &Api::launchFailed);
    const auto click = [&](const char* text) {
        auto* item = visibleText(shell, text);
        if (item)
            QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                              item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint());
        return item != nullptr;
    };
    const auto openPage = [&](Game* page) {
        return QMetaObject::invokeMethod(shell, "openDetail", Q_ARG(QVariant, QVariant::fromValue(page)));
    };

    QVERIFY(openPage(game));
    QTRY_VERIFY(visibleText(shell, "Play"));
    QTest::qWait(100);
    QVERIFY(click("Play"));
    QTRY_VERIFY(QFile::exists(pidFile));
    QTRY_VERIFY(visibleText(shell, "Cancel"));
    QVERIFY(!visibleText(shell, "Play"));
    QFile file(pidFile);
    QVERIFY(file.open(QIODevice::ReadOnly));
    const QString child = QStringLiteral("/proc/%1").arg(file.readAll().trimmed().toInt());
    QVERIFY(QFile::exists(child));

    // Only the page of the open game offers it, and it cannot be aimed
    // at another game.
    QVERIFY(openPage(other));
    QTRY_VERIFY(visibleText(shell, "Play"));
    QVERIFY(!visibleText(shell, "Cancel"));
    api.stopGame(other);
    QVERIFY(api.playing() && !api.stopping());
    QVERIFY(openPage(game));

    // Asks first, and the safe answer is the one Enter gives.
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_VERIFY(visibleText(shell, "Close Aster?"));
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_VERIFY(!visibleText(shell, "Close Aster?"));
    QVERIFY(api.playing() && !api.stopping());
    QVERIFY(click("Cancel"));
    QTRY_VERIFY(visibleText(shell, "Close game"));
    QTest::qWait(50);
    QVERIFY(click("Close game"));
    QTRY_COMPARE(finished.count(), 1);
    QTRY_VERIFY(visibleText(shell, "Play"));
    QTRY_VERIFY(!QFile::exists(child));
    QCOMPARE(failed.count(), 0);

    // One that ignores the request can be forced.
    QVERIFY(openPage(other));
    other->launch();
    QTRY_VERIFY(QFile::exists(ready));
    QVERIFY(click("Cancel"));
    QTRY_VERIFY(visibleText(shell, "Close game"));
    QTest::qWait(50);
    QVERIFY(click("Close game"));
    QTRY_VERIFY(visibleText(shell, "Closing…"));
    QTest::qWait(200);
    QVERIFY(api.playing());
    QVERIFY(click("Closing…"));
    QTRY_VERIFY(visibleText(shell, "Force close"));
    QTest::qWait(50);
    QVERIFY(click("Force close"));
    QTRY_COMPARE(finished.count(), 2);
    QVERIFY(!api.playing() && !api.stopping());
    QCOMPARE(failed.count(), 0);
    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

void UiTests::statusOnTheGamePage()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    QFile file(dir.filePath("library.json"));
    QVERIFY(file.open(QIODevice::WriteOnly));
    file.write(R"({"collections":[{"shortname":"demo","name":"Demo"}],"games":[
        {"id":"a","title":"Aster","collection":"demo"},
        {"id":"b","title":"Bramble","collection":"demo"},
        {"id":"c","title":"Clover","collection":"demo"}]})");
    file.close();
    Api api(file.fileName(), dir.filePath("config"), {}, false);
    registerRetroTypes();
    QStringList errors;
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.rootContext()->setContextProperty("screenshotPath", QString());
    engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
    QVERIFY2(!engine.rootObjects().isEmpty(), qPrintable(errors.join('\n')));
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    window->resize(1280, 720);
    QVERIFY(QTest::qWaitForWindowActive(window));
    auto* shell = window->contentItem()->childItems().value(0);
    QTest::keyClick(window, Qt::Key_E);
    QQuickItem* grid = nullptr;
    QTRY_VERIFY((grid = visibleGrid(shell)));
    QTRY_COMPARE(grid->property("count").toInt(), 3);
    QCOMPARE(shell->property("sortMode").toInt(), 0);   // by status
    QVERIFY(!visibleText(shell, "Status"));             // with no button for it

    // Open the first game and mark it beaten: it moves to the end, and
    // is still the one selected when the page closes.
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_VERIFY(shell->property("inDetail").toBool());
    QQuickItem* beaten = nullptr;
    QTRY_VERIFY((beaten = visibleText(shell, "Beaten")) && beaten->width() > 0);
    QVERIFY(visibleText(shell, "Time to beat"));
    QVERIFY(visibleText(shell, "Not rated"));
    QVERIFY(!visibleText(shell, "Add favourite"));
    QVERIFY(!visibleText(shell, "Change cover"));
    // Listed in the order you go through them.
    qreal previous = -1;
    for (const char* label : { "Not started", "Playing", "Beaten", "Mastered" }) {
        auto* item = visibleText(shell, label);
        QVERIFY2(item, label);
        const qreal x = item->mapToScene(QPointF()).x();
        QVERIFY(x > previous);
        previous = x;
    }
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                      beaten->mapToScene(QPointF(beaten->width() / 2, beaten->height() / 2)).toPoint());
    auto* game = api.library()->byId(QStringLiteral("a"));
    QCOMPARE(game->status(), QStringLiteral("beaten"));
    QTest::keyClick(window, Qt::Key_S);
    QCOMPARE(game->status(), QStringLiteral("completed"));
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(!shell->property("inDetail").toBool());
    QTRY_COMPARE(grid->property("currentIndex").toInt(), 2);

    // The top-bar filter switches between statuses, favourites and all.
    const auto clickText = [&](const char* text) {
        auto* item = visibleText(shell, text);
        if (!item || !item->width())
            return false;
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                          item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint());
        return true;
    };
    QVERIFY(clickText("Show"));
    auto* picker = shell->findChild<QQuickItem*>("gamePicker");
    QVERIFY(picker);
    const auto options = picker->property("options").value<QJSValue>().toVariant().toList();
    QStringList labels;
    for (const auto& option : options)
        labels.append(option.toMap().value("label").toString());
    QCOMPARE(labels, QStringList({"All", "★ Favourites", "Not started", "Playing", "Beaten", "Mastered"}));
    QQuickItem* chip = nullptr;
    QTRY_VERIFY((chip = visibleText(shell, "Not started")) && chip->width() > 0);
    QTest::qWait(300);
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                      chip->mapToScene(QPointF(chip->width() / 2, chip->height() / 2)).toPoint());
    QTRY_COMPARE(grid->property("count").toInt(), 2);
    QTRY_VERIFY(shell->property("picker").toString().isEmpty());
    QVERIFY(clickText("Not started"));
    QTRY_VERIFY(visibleText(shell, "All"));
    QVERIFY(clickText("All"));
    QTRY_COMPARE(grid->property("count").toInt(), 3);
    QVERIFY(clickText("Show"));
    QTRY_VERIFY(visibleText(shell, "Mastered"));
    QVERIFY(clickText("Mastered"));
    QTRY_COMPARE(grid->property("count").toInt(), 1);
    QVERIFY(clickText("Mastered"));
    QTRY_VERIFY(visibleText(shell, "★ Favourites"));
    QVERIFY(clickText("★ Favourites"));
    QTRY_VERIFY(visibleText(shell, "Favourites"));
    QVERIFY(clickText("Favourites"));
    QTRY_VERIFY(visibleText(shell, "★ Favourites"));
    QVERIFY(clickText("★ Favourites")); // Selecting it again removes the filter.
    QTRY_VERIFY(visibleText(shell, "Show"));
    QTRY_COMPARE(grid->property("count").toInt(), 3);
    auto* settings = shell->findChild<QQuickItem*>("settingsPicker");
    QVERIFY(settings && settings->isVisible());
    QCOMPARE(settings->width(), settings->height());
    QVERIFY(!visibleText(shell, "Settings"));
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                      settings->mapToScene(QPointF(settings->width() / 2, settings->height() / 2)).toPoint());
    QTRY_VERIFY(visibleText(shell, "Large"));
    QVERIFY(clickText("Large"));
    QTRY_COMPARE(shell->property("coverRows").toInt(), 3);
    QCOMPARE(qobject_cast<Memory*>(api.memoryObject())->get("coverSize").toInt(), 3);
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(shell->property("picker").toString().isEmpty());
    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

void UiTests::recentlyAddedSort()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    const QString library = dir.filePath("library.json");
    const QByteArray data = R"json({
        "collections": [
            {"shortname": "demo", "name": "Demo console", "count": 2, "year": 2001, "order": 1},
            {"shortname": "other", "name": "Other console", "count": 1, "year": 1983, "order": 2}
        ],
        "games": [
            {"id": "older", "title": "Aster", "collection": "demo", "added": 100},
            {"id": "newer", "title": "Zinnia", "collection": "demo", "added": 200},
            {"id": "elsewhere", "title": "Bramble", "collection": "other", "added": 300}
        ]
    })json";
    QFile file(library);
    QVERIFY(file.open(QIODevice::WriteOnly));
    QCOMPARE(file.write(data), data.size());
    file.close();

    const QString config = dir.filePath("config");
    {
        Api api(library, config, {}, false);
        auto* memory = qobject_cast<Memory*>(api.memoryObject());
        QVERIFY(memory);
        memory->set("collectionKey", "console:demo");
        memory->set("sortMode", "Play time");
        memory->set("sortAscending", false);
    }

    registerRetroTypes();
    for (int run = 0; run < 2; ++run) {
        Api api(library, config, {}, false);
        QQmlApplicationEngine engine;
        addCoverProvider(engine);
        engine.rootContext()->setContextProperty("api", &api);
        engine.rootContext()->setContextProperty("screenshotPath", QString());
        engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        QVERIFY(window);
        window->resize(960, 540);
        QVERIFY(QTest::qWaitForWindowActive(window));
        auto* shell = window->contentItem()->childItems().value(0);
        QVERIFY(shell);
        QTRY_COMPARE(shell->property("collectionKey").toString(), QString("console:demo"));

        GameFilterModel* gridModel = nullptr;
        for (auto* model : shell->findChildren<GameFilterModel*>()) {
            if (model->collection() == "demo")
                gridModel = model;
        }
        QVERIFY(gridModel);
        QTRY_COMPARE(gridModel->rowCount(), 2);

        // Release year takes precedence over the source order.
        const auto pick = [&](const char* text) {
            auto* chip = visibleText(shell, text);
            if (chip)
                QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                                  chip->mapToScene(QPointF(chip->width() / 2, chip->height() / 2)).toPoint());
            return chip != nullptr;
        };
        QTest::keyClick(window, Qt::Key_T);
        QTest::keyClick(window, Qt::Key_E);
        QTRY_COMPARE(shell->property("picker").toString(), QString("consoles"));
        QTRY_VERIFY(visibleText(shell, "1983"));
        QTRY_VERIFY(visibleText(shell, "2001"));
        QVERIFY(visibleText(shell, "1983")->mapToScene({}).y()
                < visibleText(shell, "2001")->mapToScene({}).y());
        QTRY_VERIFY(visibleText(shell, "Other console"));
        QTRY_VERIFY(visibleText(shell, "Other console")->width() > 0);
        QTRY_VERIFY(visibleText(visibleText(shell, "Other console")->parentItem(), "1"));
        QVERIFY(pick("Other console"));
        QTRY_COMPARE(shell->property("collectionKey").toString(), QString("console:other"));
        QTRY_COMPARE(gridModel->rowCount(), 1);
        auto* consolePicker = shell->findChild<QQuickItem*>("consolePicker");
        QVERIFY(consolePicker);
        auto* logo = consolePicker->findChild<QQuickItem*>("selectedConsoleLogo");
        QVERIFY(logo);
        QTRY_VERIFY(logo->isVisible());
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                          consolePicker->mapToScene(QPointF(10, 10)).toPoint());
        QTRY_VERIFY(visibleText(shell, "All consoles"));
        QTRY_VERIFY(visibleText(visibleText(shell, "All consoles")->parentItem(), "3"));
        QVERIFY(pick("All consoles"));
        QTRY_VERIFY(!logo->isVisible());
        QTRY_COMPARE(shell->property("collectionKey").toString(), QString("games"));
        QTRY_COMPARE(gridModel->rowCount(), 3);
        QVERIFY(QMetaObject::invokeMethod(shell, "open", Q_ARG(QVariant, "console:demo")));
        QTRY_COMPARE(gridModel->rowCount(), 2);
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!shell->property("filtersOpen").toBool());

        if (run == 0) {
            QCOMPARE(gridModel->sortMode(), QString("playTime"));
            QTest::keyClick(window, Qt::Key_S);
        }
        QTRY_COMPARE(gridModel->sortMode(), QString("added"));
        QVERIFY(!gridModel->sortAscending());
        if (run == 0)
            QTRY_VERIFY(visibleText(shell, "Sorted by New to Library"));
        QCOMPARE(gridModel->get(0)->id(), QString("newer"));
        QCOMPARE(gridModel->get(1)->id(), QString("older"));

        if (run == 1) {
            // Cycle back to Play time, then on to the new mode again.
            for (int i = 0; i < 6; ++i)
                QTest::keyClick(window, Qt::Key_S);
            QTRY_COMPARE(gridModel->sortMode(), QString("playTime"));
            QTRY_VERIFY(visibleText(shell, "Sorted by Play time"));
            QTest::keyClick(window, Qt::Key_S);
            QTRY_COMPARE(gridModel->sortMode(), QString("added"));
            QVERIFY(!gridModel->sortAscending());
        }
    }
}

void UiTests::storageProgramFails()
{
    QVERIFY(QDir().mkpath(m_home.filePath("bin")));
    const auto script = [this](const char* name, const char* body) {
        const QString path = m_home.filePath(QString("bin/") + name);
        QFile file(path);
        if (file.open(QIODevice::WriteOnly))
            file.write(QByteArray("#!/bin/sh\n") + body);
        file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        return path;
    };

    // A crash is an error, and so is a program that does not start.
    for (const QString& program : { script("crash", "echo '{\"type\":\"progress\"}'; kill -9 $$\n"), QString("/nowhere") }) {
        Storage storage(program, {}, false);
        QSignalSpy failed(&storage, &Storage::failed);
        QVERIFY(storage.run({ "backup" }));
        QTRY_COMPARE(failed.size(), 1);
        QCOMPARE(failed[0][0].toString(), QString("backup"));
        QVERIFY(!storage.busy());
    }

    // A request waits for the sizes, but not for another request.
    Storage storage(script("slow", "/bin/sleep 0.2; echo '{\"type\":\"result\",\"data\":{}}'\n"), {}, false);
    QSignalSpy finished(&storage, &Storage::finished), failed(&storage, &Storage::failed);
    QVERIFY(storage.run({ "usage" }));
    QVERIFY(storage.run({ "backup" }));
    QCOMPARE(storage.command(), QString("usage"));
    QTRY_COMPARE(storage.command(), QString("backup"));
    QVERIFY(!storage.run({ "verify" }));
    QCOMPARE(failed.size(), 1);
    QTRY_COMPARE(finished.size(), 2);

    // Nothing moves while a game runs, and no game starts while it does.
    storage.setPlaying(true);
    QVERIFY(!storage.run({ "migrate", "apply", "x" }));
    storage.setPlaying(false);
    QVERIFY(storage.run({ "migrate", "apply", "x" }));
    QVERIFY(storage.moving());
    QTRY_VERIFY(!storage.moving());
}

// The page with the real program behind it, on a small library.
void UiTests::storagePage()
{
    if (!QFileInfo::exists(QStringLiteral(RETRO_TEST_STORAGE)))
        QSKIP("Built without storage management");
    const QString home = m_home.path();
    const auto write = [&home](const QString& path, const QByteArray& text) {
        const QString full = home + '/' + path;
        QDir().mkpath(QFileInfo(full).path());
        QFile file(full);
        return file.open(QIODevice::WriteOnly) && file.write(text) == text.size();
    };
    QVERIFY(write("Games/nds/Alpha.nds", QByteArray(3000, 'a')));
    QVERIFY(write("Games/gba/Beta.gba", QByteArray(2000, 'b')));
    QVERIFY(write("Games/gba/Beta.sav", "progress"));
    QVERIFY(write("library.json", R"({"systems":[
        {"id":"nds","name":"Nintendo DS","directory":"Games/nds","extensions":["nds"],
         "emulator":{"program":"/usr/bin/true","arguments":["{file.path}"]}},
        {"id":"gba","name":"Game Boy Advance","directory":"Games/gba","extensions":["gba"],
         "emulator":{"program":"/usr/bin/true","arguments":["{file.path}"]}}]})"));

    Storage storage(QStringLiteral(RETRO_TEST_STORAGE), home + "/library.json", true);
    Keys keys(m_home.filePath("keys.json"));
    PageApi api;
    api.storage = &storage;
    api.keys = &keys;
    api.home = home;
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    QStringList errors;
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.loadData(R"(
        import QtQuick
        import "../js/Theme.js" as T
        Window {
            width: 1400; height: 1000; visible: true; color: T.color.ground
            StoragePage { objectName: "page"; anchors.fill: parent; anchors.margins: 40; focus: true }
        }
    )", QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/ui/StorageTest.qml")));
    QVERIFY2(!engine.rootObjects().isEmpty(), qPrintable(errors.join('\n')));
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    QVERIFY(window && QTest::qWaitForWindowActive(window));
    QQuickItem* page = window->contentItem();
    const auto shows = [page](const char* text) { return visibleText(page, QString::fromUtf8(text)) != nullptr; };
    const auto press = [window](std::initializer_list<Qt::Key> pressed) {
        for (const Qt::Key key : pressed)
            QTest::keyClick(window, key);
    };
    const auto shot = [window](const char* name) {
        const QString folder = qEnvironmentVariable("RETRO_TEST_SHOTS");
        if (!folder.isEmpty()) {
            QTest::qWait(300);
            window->grabWindow().save(folder + '/' + name + ".png");
        }
    };
    const auto idle = [&storage] { return !storage.busy(); };

    // Looking creates nothing.
    QTRY_VERIFY(shows("Create folders"));
    QTRY_VERIFY(!storage.usage().isEmpty() && idle());
    QVERIFY(!QFileInfo::exists(home + "/Rift"));
    QVERIFY(!shows("Move library here…"));
    shot("storage-new");

    press({ Qt::Key_Up, Qt::Key_Return });
    QTRY_VERIFY(shows("Move library here…"));
    QTRY_VERIFY(idle());
    QVERIFY(QFileInfo(home + "/Rift/ROMs").isDir());
    shot("storage");

    // The preview moves nothing, and a console can be left out.
    press({ Qt::Key_Left, Qt::Key_Left, Qt::Key_Left, Qt::Key_Return });
    QTRY_VERIFY(shows("Move 2 games…"));
    shot("storage-move");
    press({ Qt::Key_Return });
    QTRY_VERIFY(shows("Move 1 game…"));
    press({ Qt::Key_Return });
    QTRY_VERIFY(shows("Move 2 games…"));
    press({ Qt::Key_Up, Qt::Key_Return });
    QTRY_VERIFY(shows("Move 2 games?"));
    shot("storage-confirm");
    press({ Qt::Key_Escape });
    QTRY_VERIFY(!shows("Move 2 games?") && shows("Move 2 games…"));
    QVERIFY(!QFileInfo::exists(home + "/Rift/ROMs/gba"));

    press({ Qt::Key_Return, Qt::Key_Return });
    QTRY_VERIFY(shows("Your library has moved"));
    QVERIFY(QFileInfo(home + "/Rift/ROMs/gba/Beta.sav").isFile());
    QVERIFY(QFileInfo(home + "/Games/gba").isSymLink());
    shot("storage-moved");
    press({ Qt::Key_Return });
    QTRY_VERIFY(shows("Undo the last move…"));
    QTRY_VERIFY(idle());
    QVERIFY(!shows("Move library here…"));

    // The keyboard is back on the page, and undo is its last tool.
    press({ Qt::Key_Right, Qt::Key_Right, Qt::Key_Right, Qt::Key_Right, Qt::Key_Right, Qt::Key_Right,
            Qt::Key_Right, Qt::Key_Right, Qt::Key_Right, Qt::Key_Return });
    QTRY_VERIFY(shows("Move them back"));
    press({ Qt::Key_Return });
    QTRY_VERIFY(shows("Your files are back where they were"));
    QVERIFY(QFileInfo(home + "/Games/gba").isDir() && !QFileInfo(home + "/Games/gba").isSymLink());
    QVERIFY(QFileInfo(home + "/Games/gba/Beta.sav").isFile());
    press({ Qt::Key_Return });
    QTRY_VERIFY(idle());

    // A folder for one category, with the picker.
    press({ Qt::Key_Down, Qt::Key_Down, Qt::Key_Right, Qt::Key_Right, Qt::Key_Return });
    QTRY_VERIFY(shows("Use this folder  →"));
    shot("storage-picker");
    press({ Qt::Key_Escape });
    QTRY_VERIFY(!shows("Use this folder  →"));
    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

void UiTests::emulatorManagerStates()
{
    // Arch with a package manager that fails, and a stalled download.
    Fixture::Machine machine;
    QVERIFY(machine.addPacman());
    QVERIFY(machine.program("PPSSPPSDL"));
    QVERIFY(machine.program("dolphin-emu"));
    QVERIFY(Fixture::write(machine.path("fail"), "x"));
    Fixture::Network network;
    network.answers["https://archlinux.org/packages/search/json/"] = {
        R"({"results":[{"repo":"extra","epoch":0,"pkgver":"2.0","pkgrel":"1"}]})" };
    network.release("nesdev-org/MesenCE", "2.2.1", "2026-01-01T00:00:00Z", "Mesen_2.2.1_Linux_x64.zip",
                    QByteArray(1000, 'x'));
    auto& file = network.answers["https://github.com/nesdev-org/MesenCE/releases/download/2.2.1/Mesen_2.2.1_Linux_x64.zip"];
    file.body.truncate(500);
    file.stall = true;

    Emulators::Manager manager(machine.host, machine.path("emulators.json"), nullptr, &network);
    manager.setRequired({ "mesen" });
    Keys keys(machine.path("keys.json"));
    PageApi api;
    api.emulators = &manager;
    api.keys = &keys;
    api.home = machine.host.home;

    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    QStringList errors;
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.loadData(R"(
        import QtQuick
        Window {
            width: 1280; height: 1400; visible: true
            EmulatorsPage { objectName: "page"; anchors.fill: parent; focus: true }
        }
    )", QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/ui/EmulatorsTest.qml")));
    QVERIFY2(!engine.rootObjects().isEmpty(), qPrintable(errors.join('\n')));
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    QVERIFY(window && QTest::qWaitForWindowActive(window));
    QQuickItem* page = window->contentItem();
    const auto shows = [page](const char* text) { return visibleText(page, QString::fromUtf8(text)) != nullptr; };

    QTRY_VERIFY(shows("Not installed"));
    QVERIFY(shows("Installed"));
    QVERIFY(shows("Install 1 your library needs"));
    QVERIFY(shows("2 of 20 installed  ·  1 needed by your library"));

    // Every emulator has its own icon, installed or not.
    QSet<QByteArray> icons;
    for (const auto& definition : Emulators::definitions()) {
        QFile file(QStringLiteral(RETRO_TEST_QML_DIR "/ui/icons/emulators/%1.png").arg(definition.id));
        QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(definition.id));
        const QByteArray data = file.readAll();
        const QImage icon = QImage::fromData(data, "PNG");
        QVERIFY2(icon.width() >= 128 && icon.width() == icon.height(), qPrintable(definition.id));
        QVERIFY2(!icons.contains(data), qPrintable(definition.id));
        icons.insert(data);
    }

    manager.refresh();
    QTRY_COMPARE(manager.emulator("ppsspp")->source(), QString("Arch package"));
    manager.checkForUpdates();
    QTRY_VERIFY(shows("Update available"));

    // The keyboard reaches the details, and Install starts there.
    QTest::keyClick(window, Qt::Key_Right);
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_VERIFY(shows("Downloading"));
    QTRY_COMPARE(manager.emulator("mesen")->progress(), 0.5);
    QTRY_VERIFY(visibleText(page, manager.emulator("mesen")->detail()));
    QVERIFY(shows("Cancel"));

    // A package needs permission, so it is confirmed before it queues.
    QVERIFY(QMetaObject::invokeMethod(window->findChild<QQuickItem*>("page"), "act",
                                      Q_ARG(QVariant, "install"), Q_ARG(QVariant, "mgba"), Q_ARG(QVariant, "")));
    QTRY_VERIFY(shows("Install mGBA?"));
    QCOMPARE(manager.emulator("mgba")->status(), QString("missing"));
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(!shows("Install mGBA?"));
    QCOMPARE(manager.emulator("mgba")->status(), QString("missing"));
    QVERIFY(QMetaObject::invokeMethod(window->findChild<QQuickItem*>("page"), "act",
                                      Q_ARG(QVariant, "install"), Q_ARG(QVariant, "mgba"), Q_ARG(QVariant, "")));
    QTRY_VERIFY(shows("Install mGBA?"));
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_VERIFY(shows("Queued"));

    // Cancelling the download lets the queue go on, into the failure.
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_VERIFY(shows("Failed"));
    QCOMPARE(manager.emulator("mesen")->status(), QString("missing"));
    QCOMPARE(manager.emulator("mgba")->status(), QString("failed"));
    QTRY_VERIFY(!manager.busy());

    QSignalSpy closed(window->findChild<QQuickItem*>("page"), SIGNAL(closed()));
    QTest::keyClick(window, Qt::Key_Escape);
    QCOMPARE(closed.count(), 0);
    QTest::keyClick(window, Qt::Key_Escape);
    QCOMPARE(closed.count(), 1);
    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

void UiTests::missingEmulatorPrompt()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    QVERIFY(Fixture::write(dir.filePath("Paper Comet.gba"), "synthetic"));
    // The console decides the emulator, so an export's reason for not
    // starting the game no longer applies.
    QVERIFY(Fixture::write(dir.filePath("library.json"), R"json({
        "collections": [{"shortname": "gba", "name": "Game Boy Advance", "count": 1}],
        "games": [{"id": "one", "title": "Paper Comet", "collection": "gba", "file": "Paper Comet.gba",
                   "launch": "false", "blocked": "not found on PATH"}]
    })json"));
    Api api(dir.filePath("library.json"), dir.filePath("config"), {}, false);
    registerRetroTypes();
    QStringList errors;
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.rootContext()->setContextProperty("screenshotPath", QString());
    engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
    QVERIFY(!engine.rootObjects().isEmpty());
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    QVERIFY(window && QTest::qWaitForWindowActive(window));
    auto* shell = window->contentItem()->childItems().value(0);
    Game* game = api.library()->byId("one");
    QVERIFY(game && game->playable());

    QSignalSpy finished(&api, &Api::gameFinished);
    game->launch();
    QTRY_VERIFY(visibleText(shell, "mGBA plays Paper Comet"));
    QCOMPARE(finished.count(), 0);
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(!visibleText(shell, "mGBA plays Paper Comet"));

    // Once it is there the prompt offers the game, and Retro comes back
    // after it.
    game->launch();
    QTRY_VERIFY(visibleText(shell, "mGBA plays Paper Comet"));
    const QString log = m_home.filePath("played");
    QVERIFY(Fixture::write(m_home.filePath("bin/mgba-qt"),
                           "#!/bin/sh\necho \"$@\" > '" + QFile::encodeName(log) + "'\n", true));
    api.emulators()->refresh();
    QTRY_VERIFY(visibleText(shell, "mGBA is installed"));
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_COMPARE(finished.count(), 1);
    QCOMPARE(Fixture::read(log), "-f " + QFile::encodeName(game->file()) + "\n");
    QTRY_VERIFY(window->isVisible());
    QVERIFY(!visibleText(shell, "mGBA is installed"));

    // Settings also opens the manager when there is no catalogue.
    QTest::keyClick(window, Qt::Key_Comma);
    QQuickItem* entry = nullptr;
    QTRY_VERIFY((entry = visibleText(shell, "Emulators")) && entry->width() > 0);
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                      entry->mapToScene(QPointF(entry->width() / 2, entry->height() / 2)).toPoint());
    QTRY_COMPARE(shell->property("page").toString(), QString("emulators"));
    QTRY_VERIFY(visibleText(shell, "1 of 20 installed"));
    QTest::keyClick(window, Qt::Key_Escape);
    QTRY_VERIFY(shell->property("page").toString().isEmpty());
    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

void UiTests::packagePrompt()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    QVERIFY(Fixture::write(dir.filePath("Paper Comet.cia"), Fixture::cia(0x0004000000076500, 3, false)));
    QVERIFY(Fixture::write(dir.filePath("library.json"), R"json({
        "collections": [{"shortname": "n3ds", "name": "Nintendo 3DS", "count": 1}],
        "games": [{"id": "one", "title": "Paper Comet", "collection": "n3ds", "file": "Paper Comet.cia"}]
    })json"));
    const QString log = m_home.filePath("installed");
    QVERIFY(Fixture::write(m_home.filePath("bin/azahar"),
                           "#!/bin/sh\necho \"$@\" > '" + QFile::encodeName(log) + "'\n", true));
    Api api(dir.filePath("library.json"), dir.filePath("config"), {}, false);
    registerRetroTypes();
    QStringList errors;
    QQmlApplicationEngine engine;
    addCoverProvider(engine);
    connect(&engine, &QQmlEngine::warnings, this, [&errors](const QList<QQmlError>& warnings) {
        for (const QQmlError& warning : warnings)
            errors.append(warning.toString());
    });
    engine.rootContext()->setContextProperty("api", &api);
    engine.rootContext()->setContextProperty("screenshotPath", QString());
    engine.load(QUrl::fromLocalFile(QStringLiteral(RETRO_TEST_QML_DIR "/Main.qml")));
    QVERIFY(!engine.rootObjects().isEmpty());
    auto* window = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    QVERIFY(window && QTest::qWaitForWindowActive(window));
    auto* shell = window->contentItem()->childItems().value(0);

    api.library()->byId("one")->launch();
    QTRY_VERIFY(visibleText(shell, "Paper Comet has to be installed first"));
    QVERIFY(visibleText(shell, "Install in Azahar"));
    QTest::keyClick(window, Qt::Key_Return);
    QTRY_COMPARE(Fixture::read(log), "--install " + QFile::encodeName(dir.filePath("Paper Comet.cia")) + "\n");
    QVERIFY2(errors.isEmpty(), qPrintable(errors.join('\n')));
}

QTEST_MAIN(UiTests)
#include "ui_tests.moc"
