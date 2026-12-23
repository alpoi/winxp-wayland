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

// Draw a frame fitted to `rect` as XP's uxtheme does: the SizingMargins' edges and corners as
// they are, the middle stretched, each pixel taking the source pixel under its centre.
// Smaller than its SizingMargins, the edges shrink in proportion.
// With `tile`, the middle is tiled instead (SizingType 2). Returns false, drawing nothing, when
// the bitmap is missing.
bool draw(QPainter *painter, const QRect &rect, const QString &name, int index, int count,
          const QMargins &sizing, bool tile = false);

}  // namespace luna
