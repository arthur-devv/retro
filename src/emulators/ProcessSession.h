#pragma once
#include "Provider.h"

#include <QHash>
#include <QProcess>
#include <QStringList>

namespace Emulators {

struct Command {
    QString program;        // absolute path
    QStringList arguments;
    QHash<QString, QString> environment; // added to Retro's own
};

// A game running in another program.
class ProcessSession : public GameSession {
    Q_OBJECT
public:
    ProcessSession(Command command, const QString& directory, const QString& name,
                   QObject* parent = nullptr);

    void start() override;
    void requestStop(bool force) override;
    QString name() const override { return m_name; }
    QString explain(int code) const override { return m_exits.value(code); }
    void setExits(const QHash<int, QString>& exits) { m_exits = exits; }

private:
    Command m_command;
    QString m_name;
    QHash<int, QString> m_exits;
    QProcess m_process;
};

} // namespace Emulators
