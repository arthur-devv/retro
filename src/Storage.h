#pragma once
#include <QObject>
#include <QProcess>
#include <QStringList>
#include <QVariant>

// The storage page's side of rift-storage, the program that does all the
// work on files. One command runs at a time and answers in lines of JSON.
//
// It is a program of its own rather than a library so that a migration goes
// on when this window closes, and because the interface that replaces this
// one uses the same Rust code directly.
class Storage : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool available READ available CONSTANT)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    // The command that is running: "usage", "migrate apply".
    Q_PROPERTY(QString command READ command NOTIFY busyChanged)
    Q_PROPERTY(bool canCancel READ canCancel NOTIFY busyChanged)
    Q_PROPERTY(QString activity READ activity NOTIFY progressChanged)
    // 0 to 1, or below 0 when the total is not known.
    Q_PROPERTY(double progress READ progress NOTIFY progressChanged)
    // The last answers to "status" and "usage".
    Q_PROPERTY(QVariantMap status READ status NOTIFY statusChanged)
    Q_PROPERTY(QVariantMap usage READ usage NOTIFY usageChanged)

public:
    // The library is either an export or a folder configuration.
    Storage(const QString& program, const QString& library, bool isConfig, QObject* parent = nullptr);
    ~Storage() override;

    // Where rift-storage is installed, or empty when this build lacks it.
    static QString find();

    bool available() const { return !m_program.isEmpty(); }
    bool busy() const { return m_process != nullptr; }
    QString command() const { return m_command; }
    bool canCancel() const;
    QString activity() const { return m_activity; }
    double progress() const { return m_progress; }
    QVariantMap status() const { return m_status; }
    QVariantMap usage() const { return m_usage; }

    // Files are changing places, so no game should start.
    bool moving() const;
    // While a game runs its files must stay where they are.
    void setPlaying(bool playing) { m_playing = playing; }

    // Waits for "status" and "usage". Any other command that is running
    // makes this false, after failed().
    Q_INVOKABLE bool run(const QStringList& arguments);
    Q_INVOKABLE void refresh();
    Q_INVOKABLE void cancel();
    Q_INVOKABLE void openFolder(const QString& path);

signals:
    void busyChanged();
    void progressChanged();
    void statusChanged();
    void usageChanged();
    void finished(const QString& command, const QVariant& data);
    void failed(const QString& command, const QString& kind, const QString& message);
    void notice(const QString& text);
    // Files the library shows may have moved, or new ones arrived.
    void libraryChanged();

private:
    void read();
    void ended();

    QString m_program;
    QStringList m_library;
    QProcess* m_process = nullptr;
    QString m_command;
    QStringList m_next;
    QByteArray m_pending;
    QVariantMap m_answer;
    QString m_activity;
    double m_progress = -1;
    QVariantMap m_status;
    QVariantMap m_usage;
    bool m_playing = false;
    bool m_cancelled = false;
};
