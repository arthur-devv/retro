#pragma once
#include "Installation.h"

#include <QHash>
#include <QString>

namespace Emulators {

// melonDS starts with nothing assigned, neither keys nor a controller, so
// a first game cannot be played. These fill that gap, and only that gap:
// a device with any DS button assigned is left alone.

// melonDS's number for each DS button on this controller. "mapping" is
// SDL's, as SDL_GameControllerMapping gives it. Empty when the numbers
// cannot be known.
QHash<QString, int> melonButtons(const QString& mapping, Source source);

// The settings with defaults added, or the same text when there is
// nothing to add.
QString withMelonControls(const QString& settings, const QHash<QString, int>& buttons);

// Do it for an installation, before a game starts.
void prepareMelonControls(const Definition& emulator, const Installation& installation,
                          const QString& mapping, const Host& host);

} // namespace Emulators
