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

// Fill map[at, at + to) with the source pixels first..first + count that `to` pixels take when
// stretched as XP does: the pixel under each one's centre. A centre exactly on a boundary takes
// the later pixel across, but the earlier one down (the scroll bar's thumb: its 12px middle
// stretched to 13 rows takes row 5 twice, to 23 columns column 6; a spin box's up button: its 8px
// middle squeezed to 1 row takes row 3, to 2 rows 1 and 5). Down, XP steps in 16.16 fixed
// point.
void stretch(QList<int> &map, int at, int to, int first, int count, bool rows)
{
    if (to <= 0)
        return;
    const qint64 step = (qint64(count) << 16) / to;
    for (int i = 0; i < to; ++i)
        map[at + i] = first + (rows ? int((step / 2 + i * step - 1) >> 16)
                                    : (2 * i + 1) * count / (2 * to));
}

// For each of `to` pixels along an axis, the source pixel it takes from `from`: `start` and
// `end` pixels kept at each edge, the middle stretched, or tiled from its start. Smaller than
// its edges, the edges shrink in proportion, each stretched to its share (the smallest thumb).
QList<int> fit(int from, int to, int start, int end, bool tile, bool rows)
{
    QList<int> map(to);
    const int middle = from - start - end;
    const int stretched = to - start - end;
    if (stretched < 0 || middle <= 0) {
        const int head = to * start / (start + end);
        stretch(map, 0, head, 0, start, rows);
        stretch(map, head, to - head, from - end, end, rows);
        return map;
    }
    for (int i = 0; i < start; ++i)
        map[i] = i;
    for (int i = 0; i < end; ++i)
        map[to - end + i] = from - end + i;
    if (tile) {
        for (int i = 0; i < stretched; ++i)
            map[start + i] = start + i % middle;
    } else {
        stretch(map, start, stretched, start, middle, rows);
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
          const QMargins &sizing, bool tile, Side side)
{
    if (rect.isEmpty())
        return true;
    const bool upright = side == Side::Top || side == Side::Bottom;
    const QSize size = upright ? rect.size() : rect.size().transposed();
    const QString key = QStringLiteral("winxp-luna-%1-%2-%3x%4-%5")
                            .arg(name)
                            .arg(index)
                            .arg(size.width())
                            .arg(size.height())
                            .arg(int(side));
    QPixmap pixmap;
    if (!QPixmapCache::find(key, &pixmap)) {
        const QImage source = frame(name, index, count);
        if (source.isNull())
            return false;
        const QList<int> xs = fit(source.width(), size.width(), sizing.left(), sizing.right(),
                                    tile, false);
        const QList<int> ys = fit(source.height(), size.height(), sizing.top(), sizing.bottom(),
                                    tile, true);
        QImage out(size, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < out.height(); ++y) {
            const auto *in = reinterpret_cast<const QRgb *>(source.constScanLine(ys[y]));
            auto *line = reinterpret_cast<QRgb *>(out.scanLine(y));
            for (int x = 0; x < out.width(); ++x)
                line[x] = in[xs[x]];
        }
        if (!upright)
            out = out.transformed(QTransform().rotate(90));
        if (side == Side::Bottom)
            out = out.flipped(Qt::Vertical);
        else if (side == Side::Left)
            out = out.flipped(Qt::Horizontal);
        pixmap = QPixmap::fromImage(out);
        QPixmapCache::insert(key, pixmap);
    }
    painter->drawPixmap(rect.topLeft(), pixmap);
    return true;
}

}  // namespace luna
