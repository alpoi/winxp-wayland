#include "luna.h"

#include <QHash>
#include <QPainter>
#include <QPixmap>
#include <QPixmapCache>
#include <QStandardPaths>

namespace luna {

namespace {

// The whole bitmap, loaded once. winxp-session puts the assets first on XDG_DATA_DIRS.
const QImage &bitmap(const QString &name)
{
    static QHash<QString, QImage> cache;
    auto it = cache.find(name);
    if (it == cache.end()) {
        const QString path = QStandardPaths::locate(QStandardPaths::GenericDataLocation,
                                                    QStringLiteral("winxp/luna/qt/") + name +
                                                        QStringLiteral(".png"));
        QImage image;
        if (!path.isEmpty())
            image = QImage(path).convertToFormat(QImage::Format_ARGB32_Premultiplied);
        it = cache.insert(name, image);
    }
    return *it;
}

// For each of `to` pixels along an axis, the source pixel it takes from `from`: `start` and
// `end` pixels kept at each edge, the rest by each pixel's centre.
QList<int> fit(int from, int to, int start, int end)
{
    QList<int> map(to);
    const int middle = from - start - end;
    const int stretched = to - start - end;
    if (stretched <= 0 || middle <= 0) {
        // Smaller than its edges: the whole bitmap scaled, by centres.
        for (int i = 0; i < to; ++i)
            map[i] = (2 * i + 1) * from / (2 * to);
        return map;
    }
    for (int i = 0; i < to; ++i) {
        if (i < start)
            map[i] = i;
        else if (i >= to - end)
            map[i] = from - (to - i);
        else
            map[i] = start + (2 * (i - start) + 1) * middle / (2 * stretched);
    }
    return map;
}

}  // namespace

QImage frame(const QString &name, int index, int count)
{
    const QImage &image = bitmap(name);
    if (image.isNull())
        return {};
    const int height = image.height() / count;
    return image.copy(0, index * height, image.width(), height);
}

bool draw(QPainter *painter, const QRect &rect, const QString &name, int index, int count,
          const QMargins &sizing)
{
    if (rect.isEmpty())
        return true;
    const QString key = QStringLiteral("winxp-luna-%1-%2-%3x%4")
                            .arg(name)
                            .arg(index)
                            .arg(rect.width())
                            .arg(rect.height());
    QPixmap pixmap;
    if (!QPixmapCache::find(key, &pixmap)) {
        const QImage source = frame(name, index, count);
        if (source.isNull())
            return false;
        const QList<int> xs = fit(source.width(), rect.width(), sizing.left(), sizing.right());
        const QList<int> ys = fit(source.height(), rect.height(), sizing.top(), sizing.bottom());
        QImage out(rect.size(), QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < out.height(); ++y) {
            const auto *in = reinterpret_cast<const QRgb *>(source.constScanLine(ys[y]));
            auto *line = reinterpret_cast<QRgb *>(out.scanLine(y));
            for (int x = 0; x < out.width(); ++x)
                line[x] = in[xs[x]];
        }
        pixmap = QPixmap::fromImage(out);
        QPixmapCache::insert(key, pixmap);
    }
    painter->drawPixmap(rect.topLeft(), pixmap);
    return true;
}

}  // namespace luna
