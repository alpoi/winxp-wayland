// Luna's bitmaps, as tools/extract-assets saves them from the user's own luna.msstyles into the
// assets' winxp/luna/qt/: whole, their frames (states) stacked top to bottom.
#pragma once

#include <QImage>
#include <QMargins>
#include <QRect>

class QPainter;

namespace luna {

// Frame `index` of `count` of the bitmap NAME.png, or a null image without assets.
QImage frame(const QString &name, int index, int count);

// The side a control's bitmap, made for the top, is turned to: mirrored at the bottom; on the left
// and the right its top faces outwards and its left edge is at the top.
enum class Side { Top, Bottom, Left, Right };

// Draw a frame fitted to `rect` as XP's uxtheme does: the SizingMargins' edges and corners as
// they are, the middle stretched, each pixel taking the source pixel under its centre.
// Smaller than its SizingMargins, the edges shrink in proportion.
// With `tile`, the middle is tiled instead (SizingType 2). Returns false, drawing nothing, when
// the bitmap is missing. `rect` is where it ends up: the bitmap is fitted first, then turned.
bool draw(QPainter *painter, const QRect &rect, const QString &name, int index, int count,
          const QMargins &sizing, bool tile = false, Side side = Side::Top);

}  // namespace luna
