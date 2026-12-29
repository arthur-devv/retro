#pragma once
#include <QSortFilterProxyModel>
#include <QStringList>

class Game;

// Filtering and sorting, in C++.
//
// The Pegasus theme did this with QML expression filters, which are
// evaluated in a context that cannot see the file's JS imports — they
// threw on every row, and because a throwing filter yields false and the
// proxy reads that as "keep", every facet silently passed the whole
// library through. Expressing the rules once, here, removes both the
// trap and the duplication.
class GameFilterModel : public QSortFilterProxyModel {
    Q_OBJECT
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)
    Q_PROPERTY(QString collection READ collection WRITE setCollection NOTIFY criteriaChanged)
    Q_PROPERTY(QString search READ search WRITE setSearch NOTIFY criteriaChanged)
    Q_PROPERTY(FavouriteFilter favouriteFilter READ favouriteFilter WRITE setFavouriteFilter NOTIFY criteriaChanged)
    Q_PROPERTY(bool favouritesOnly READ favouritesOnly WRITE setFavouritesOnly NOTIFY criteriaChanged)
    Q_PROPERTY(QStringList genres READ genres WRITE setGenres NOTIFY criteriaChanged)
    Q_PROPERTY(QStringList decades READ decades WRITE setDecades NOTIFY criteriaChanged)
    Q_PROPERTY(QStringList franchises READ franchises WRITE setFranchises NOTIFY criteriaChanged)
    Q_PROPERTY(QString completion READ completion WRITE setCompletion NOTIFY criteriaChanged)
    Q_PROPERTY(bool playableOnly READ playableOnly WRITE setPlayableOnly NOTIFY criteriaChanged)
    Q_PROPERTY(bool playedOnly READ playedOnly WRITE setPlayedOnly NOTIFY criteriaChanged)
    Q_PROPERTY(QString sortMode READ sortMode WRITE setSortMode NOTIFY criteriaChanged)
    Q_PROPERTY(bool sortAscending READ sortAscending WRITE setSortAscending NOTIFY criteriaChanged)

public:
    enum FavouriteFilter { AnyFavourite, Favourites, NotFavourites };
    Q_ENUM(FavouriteFilter)

    explicit GameFilterModel(QObject* parent = nullptr);

    QString collection() const { return m_collection; }
    QString search() const { return m_search; }
    FavouriteFilter favouriteFilter() const { return m_favouriteFilter; }
    bool favouritesOnly() const { return m_favouriteFilter == Favourites; }
    QStringList genres() const { return m_genres; }
    QStringList decades() const { return m_decades; }
    QStringList franchises() const { return m_franchises; }
    QString completion() const { return m_completion; }
    bool playableOnly() const { return m_playableOnly; }
    bool playedOnly() const { return m_playedOnly; }
    QString sortMode() const { return m_sortMode; }
    bool sortAscending() const { return m_ascending; }

    void setCollection(const QString& v);
    void setSearch(const QString& v);
    void setFavouriteFilter(FavouriteFilter v);
    void setFavouritesOnly(bool v) { setFavouriteFilter(v ? Favourites : AnyFavourite); }
    void setGenres(const QStringList& v);
    void setDecades(const QStringList& v);
    void setFranchises(const QStringList& v);
    void setCompletion(const QString& v);
    void setPlayableOnly(bool v);
    void setPlayedOnly(bool v);
    void setSortMode(const QString& v);
    void setSortAscending(bool v);

    Q_INVOKABLE Game* get(int row) const;
    // Where a game is now, or -1 when it is filtered out.
    Q_INVOKABLE int indexOf(Game* game) const;

    // The vocabulary the filter panel offers, counted from the source.
    Q_INVOKABLE QVariantList genreOptions() const;
    Q_INVOKABLE QVariantList decadeOptions() const;
    Q_INVOKABLE QVariantList franchiseOptions() const;

    static QStringList genresOf(const QString& field);
    static QString decadeOf(int year);

signals:
    void countChanged();
    void criteriaChanged();

protected:
    bool filterAcceptsRow(int row, const QModelIndex& parent) const override;
    bool lessThan(const QModelIndex& a, const QModelIndex& b) const override;

private:
    Game* gameAt(int sourceRow) const;
    void bump();

    QString m_collection, m_search, m_completion, m_sortMode = QStringLiteral("franchise");
    QStringList m_genres, m_decades, m_franchises;
    FavouriteFilter m_favouriteFilter = AnyFavourite;
    bool m_playableOnly = false, m_playedOnly = false;
    bool m_ascending = true;
};
