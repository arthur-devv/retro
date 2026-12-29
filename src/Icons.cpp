#include "Icons.h"

#include <QBuffer>
#include <QColor>
#include <QHash>
#include <QImageReader>

namespace {

// 24 by 24. "@" stands for the colour, for the parts that are filled.
const QHash<QString, QByteArray>& shapes()
{
    static const QHash<QString, QByteArray> all {
        { "search", R"(<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>)" },
        { "close", R"(<path d="M6 6l12 12M18 6L6 18"/>)" },
        { "check", R"(<path d="M5 12.5l4.5 4.5L19 7.5"/>)" },
        { "back", R"(<path d="M20 12H4.5M11 5.5L4.5 12l6.5 6.5"/>)" },
        { "up", R"(<path d="M12 19.5v-15M6 10.5l6-6 6 6"/>)" },
        { "down", R"(<path d="M12 4.5v15M6 13.5l6 6 6-6"/>)" },
        { "open", R"(<path d="M6 9.5l6 6 6-6"/>)" },
        { "next", R"(<path d="M9.5 6l6 6-6 6"/>)" },
        { "previous", R"(<path d="M14.5 6l-6 6 6 6"/>)" },
        { "refresh", R"(<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3L20 9.4M20 4.4v5h-5"/>)" },
        { "play", R"(<path fill="@" d="M8 5.6v12.8L18.5 12z"/>)" },
        { "star", R"(<path d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z"/>)" },
        { "starred", R"(<path fill="@" d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z"/>)" },
        { "image", R"(<rect x="3.5" y="5" width="17" height="14" rx="2.5"/><circle cx="8.7" cy="9.8" r="1.4"/>
                      <path d="M4 17l5-4.6 3.6 3.4 2.9-2.7 4.8 4.4"/>)" },
        { "dice", R"(<rect x="4" y="4" width="16" height="16" rx="4"/><g fill="@" stroke="none"><circle cx="8.6" cy="8.6" r="1.4"/>
                     <circle cx="15.4" cy="8.6" r="1.4"/><circle cx="12" cy="12" r="1.4"/><circle cx="8.6" cy="15.4" r="1.4"/>
                     <circle cx="15.4" cy="15.4" r="1.4"/></g>)" },
        { "clock", R"(<circle cx="12" cy="12" r="8.3"/><path d="M12 7.4V12l3.2 2"/>)" },
        { "calendar", R"(<rect x="4" y="5.2" width="16" height="14.8" rx="3"/><path d="M4 10.2h16M8.2 3.2v4M15.8 3.2v4"/>)" },
        { "flag", R"(<path d="M6 21V4h12l-2.6 4.3L18 12.6H6"/>)" },
        { "trophy", R"(<path d="M8 4h8v5.5a4 4 0 0 1-8 0zM8 5.8H4.4v1A3.4 3.4 0 0 0 8 10.2M16 5.8h3.6v1a3.4 3.4 0 0 1-3.6 3.4M12 13.5V17M8.3 20h7.4M9.7 17h4.6"/>)" },
        { "games", R"(<path d="M7.2 7.5h9.6a4.4 4.4 0 0 1 4.3 5.3l-.6 3a2.4 2.4 0 0 1-4.2 1.1L14.8 15H9.2l-1.5 1.9a2.4 2.4 0 0 1-4.2-1.1l-.6-3a4.4 4.4 0 0 1 4.3-5.3zM8.2 9.8v3M6.7 11.3h3"/>
                      <g fill="@" stroke="none"><circle cx="14.6" cy="12.3" r="1"/><circle cx="17" cy="10.3" r="1"/></g>)" },
    };
    return all;
}

} // namespace

QImage Icons::requestImage(const QString& id, QSize* size, const QSize& requestedSize)
{
    const QByteArray shape = shapes().value(id.section(QLatin1Char('/'), 0, 0));
    const QColor color(QLatin1Char('#') + id.section(QLatin1Char('/'), 1, 1));
    if (shape.isEmpty() || !color.isValid())
        return {};
    QByteArray svg = R"(<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="@" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">)"
        + shape + "</svg>";
    svg.replace('@', color.name().toLatin1());
    QBuffer buffer(&svg);
    buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer, "svg");
    const int side = qBound(8, qMax(requestedSize.width(), requestedSize.height()), 512);
    reader.setScaledSize({ side, side });
    const QImage image = reader.read();
    if (size)
        *size = image.size();
    return image;
}
