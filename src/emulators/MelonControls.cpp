#include "MelonControls.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSet>
#include <QStringList>

namespace Emulators {
namespace {

const QStringList& dsButtons()
{
    static const QStringList names{ "A", "B", "X", "Y", "L", "R", "Start", "Select",
                                    "Up", "Down", "Left", "Right" };
    return names;
}

QHash<QString, int> keyboard()
{
    return { { "A", Qt::Key_X }, { "B", Qt::Key_Z }, { "X", Qt::Key_S }, { "Y", Qt::Key_A },
             { "L", Qt::Key_Q }, { "R", Qt::Key_W },
             { "Start", Qt::Key_Return }, { "Select", Qt::Key_Backspace },
             { "Up", Qt::Key_Up }, { "Down", Qt::Key_Down },
             { "Left", Qt::Key_Left }, { "Right", Qt::Key_Right } };
}

// melonDS packs a button or hat in the low half of a number and an axis
// in the high half, and accepts either.
constexpr int noButton = 0xFFFF;
int axisCode(int axis, bool negative) { return 0x10000 | (negative ? 1 << 20 : 0) | (axis << 24); }

// One input of an SDL mapping, such as b3, h0.4, a1, -a1 or a1~. A whole
// axis stands for the half of it that "negative" names.
int inputCode(const QString& input, bool negative)
{
    static const QRegularExpression button(QStringLiteral("\\Ab([0-9]{1,2})\\z")),
        hat(QStringLiteral("\\Ah([0-9])\\.([1248])\\z")),
        axis(QStringLiteral("\\A([+-]?)a([0-9])(~?)\\z"));
    if (const auto match = button.match(input); match.hasMatch())
        return match.captured(1).toInt();
    if (const auto match = hat.match(input); match.hasMatch())
        return 0x100 | (match.captured(1).toInt() << 4) | match.captured(2).toInt();
    if (const auto match = axis.match(input); match.hasMatch()) {
        if (!match.captured(1).isEmpty())
            negative = match.captured(1) == QLatin1String("-");
        else if (!match.captured(3).isEmpty())
            negative = !negative;
        return axisCode(match.captured(2).toInt(), negative) | noButton;
    }
    return -1;
}

// Controllers that SDL reads itself, without the kernel's driver, in the
// old SDL the official melonDS release carries.
bool readByBundledSdl(const QString& guid)
{
    static const QSet<QString> known{
        "057e:2009",                                        // Switch Pro
        "054c:05c4", "054c:09cc", "054c:0ba0", "054c:0ce6"  // DualShock 4, DualSense
    };
    const auto word = [&guid](int at) { return guid.mid(at + 2, 2) + guid.mid(at, 2); };
    return known.contains(word(8) + QLatin1Char(':') + word(16));
}

// Add defaults to one section, unless it assigns something already.
void fill(QStringList& lines, const QString& section, const QHash<QString, int>& defaults)
{
    if (defaults.isEmpty())
        return;
    const QString header = QLatin1Char('[') + section + QLatin1Char(']');
    qsizetype start = -1, end = lines.size();
    for (qsizetype i = 0; i < lines.size(); ++i) {
        const QString line = lines.at(i).trimmed();
        if (start < 0) {
            if (line == header)
                start = i;
        } else if (line.startsWith(QLatin1Char('['))) {
            end = i;
            break;
        }
    }

    QHash<QString, qsizetype> unset;
    for (qsizetype i = start + 1; start >= 0 && i < end; ++i) {
        const QString line = lines.at(i);
        const QString key = line.section(QLatin1Char('='), 0, 0).trimmed();
        if (!line.contains(QLatin1Char('=')) || !dsButtons().contains(key))
            continue;
        if (line.section(QLatin1Char('='), 1).trimmed() != QLatin1String("-1"))
            return;
        unset.insert(key, i);
    }

    if (start < 0) {
        while (!lines.isEmpty() && lines.last().trimmed().isEmpty())
            lines.removeLast();
        if (!lines.isEmpty())
            lines.append(QString());
        start = lines.size();
        lines << header << QString();
    }
    QStringList added;
    for (const QString& name : dsButtons()) {
        const int code = defaults.value(name, -1);
        if (code == -1)
            continue;
        const QString line = QStringLiteral("%1 = %2").arg(name).arg(code);
        if (unset.contains(name))
            lines[unset.value(name)] = line;
        else
            added.append(line);
    }
    for (qsizetype i = 0; i < added.size(); ++i)
        lines.insert(start + 1 + i, added.at(i));
}

} // namespace

QHash<QString, int> melonButtons(const QString& mapping, Source source)
{
    const QStringList fields = mapping.split(QLatin1Char(','));
    const QString guid = fields.first().toLower();
    if (guid.size() != 32)
        return {};
    QHash<QString, QString> inputs;
    for (const QString& field : fields.mid(2)) {
        const qsizetype colon = field.indexOf(QLatin1Char(':'));
        if (colon > 0)
            inputs.insert(field.left(colon), field.mid(colon + 1));
    }

    // SDL marks the controllers it reads itself with an "h". Newer
    // versions number their buttons differently, so what Retro sees is
    // not what the SDL inside the official release sees.
    if (source == Source::Upstream && guid.mid(28, 2) == QLatin1String("68")) {
        if (!readByBundledSdl(guid))
            return {};
        inputs = { { "a", "b0" }, { "b", "b1" }, { "x", "b2" }, { "y", "b3" },
                   { "back", "b4" }, { "start", "b6" }, { "leftshoulder", "b9" }, { "rightshoulder", "b10" },
                   { "dpup", "b11" }, { "dpdown", "b12" }, { "dpleft", "b13" }, { "dpright", "b14" },
                   { "leftx", "a0" }, { "lefty", "a1" } };
    }

    QHash<QString, int> result;
    const auto assign = [&](const char* ds, const char* sdl) {
        const int code = inputCode(inputs.value(QLatin1String(sdl)), false);
        if (code != -1)
            result.insert(QLatin1String(ds), code);
    };
    assign("A", "a");
    assign("B", "b");
    assign("X", "x");
    assign("Y", "y");
    assign("L", "leftshoulder");
    assign("R", "rightshoulder");
    assign("Start", "start");
    assign("Select", "back");

    // The d-pad and the left stick both steer, where one number has room
    // for the two of them.
    const auto direct = [&](const char* ds, const char* pad, const char* stick, bool negative) {
        const int first = inputCode(inputs.value(QLatin1String(pad)), negative);
        const int second = inputCode(inputs.value(QLatin1String(stick)), negative);
        const bool room = first != -1 && !(first & 0x10000) && second != -1 && (second & 0x10000);
        const int code = room ? first | (second & ~noButton) : first != -1 ? first : second;
        if (code != -1)
            result.insert(QLatin1String(ds), code);
    };
    direct("Up", "dpup", "lefty", true);
    direct("Down", "dpdown", "lefty", false);
    direct("Left", "dpleft", "leftx", true);
    direct("Right", "dpright", "leftx", false);
    return result;
}

QString withMelonControls(const QString& settings, const QHash<QString, int>& buttons)
{
    // melonDS always writes plain [Instance0.…] sections. Anything else
    // was written by hand, and is not for Retro to edit.
    static const QRegularExpression unusual(QStringLiteral("^\\s*Instance0\\s*[.=]"),
                                            QRegularExpression::MultilineOption);
    if (settings.contains(unusual))
        return settings;
    QStringList lines = settings.split(QLatin1Char('\n'));
    const QStringList before = lines;
    fill(lines, QStringLiteral("Instance0.Keyboard"), keyboard());
    fill(lines, QStringLiteral("Instance0.Joystick"), buttons);
    if (lines == before)
        return settings;

    // melonDS stores values of its own in the parent section, and crashes
    // when it saves them if the file only implied that there was one.
    const QString parent = QStringLiteral("[Instance0]");
    qsizetype child = -1;
    for (qsizetype i = 0; i < lines.size(); ++i) {
        const QString line = lines.at(i).trimmed();
        if (line == parent)
            return lines.join(QLatin1Char('\n'));
        if (child < 0 && line.startsWith(QLatin1String("[Instance0.")))
            child = i;
    }
    lines.insert(child, QString());
    lines.insert(child, parent);
    return lines.join(QLatin1Char('\n'));
}

void prepareMelonControls(const Definition& emulator, const Installation& installation,
                          const QString& mapping, const Host& host)
{
    if (emulator.controllers.isEmpty())
        return;
    const QString path = resolve(emulator.controllers.first(), installation, host);
    const QFileInfo info(path);
    QString settings;
    if (info.exists() || info.isSymLink()) {
        constexpr qint64 limit = 1024 * 1024;
        QFile file(path);
        if (!info.isFile() || !file.open(QIODevice::ReadOnly))
            return;
        const QByteArray data = file.read(limit + 1);
        settings = QString::fromUtf8(data);
        if (data.size() > limit || settings.toUtf8() != data)
            return;
    } else if (QFileInfo::exists(info.absolutePath() + QStringLiteral("/melonDS.ini"))) {
        // melonDS imports the settings of an older version only while it
        // has none of its own.
        return;
    }

    const QString filled = withMelonControls(settings, melonButtons(mapping, installation.source));
    if (filled == settings)
        return;
    // The game can still be played with a mouse, so a failure is only logged.
    QSaveFile file(path);
    const QByteArray data = filled.toUtf8();
    if (!QDir().mkpath(info.absolutePath()) || !file.open(QIODevice::WriteOnly)
        || file.write(data) != data.size() || !file.commit())
        qWarning("melonDS: could not save default controls: %s", qPrintable(file.errorString()));
}

} // namespace Emulators
