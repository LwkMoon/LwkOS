/*
    SPDX-License-Identifier: GPL-2.0-or-later
*/

#include "senses.h"

#include "effect/effecthandler.h"
#include "effect/effectwindow.h"

#include <QFile>
#include <QStandardPaths>
#include <fcntl.h>
#include <sys/mman.h>
#include <unistd.h>

namespace KWin
{

SensesEffect::SensesEffect()
{
    const QByteArray path = QFile::encodeName(QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + QStringLiteral("/lwkos-senses"));
    unlink(path.constData());
    const int file = open(path.constData(), O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (file < 0) {
        qWarning("lwksenses: no place for the file");
        return;
    }
    if (ftruncate(file, sizeof(Sheet)) == 0) {
        void *memory = mmap(nullptr, sizeof(Sheet), PROT_READ | PROT_WRITE, MAP_SHARED, file, 0);
        if (memory != MAP_FAILED) {
            m_sheet = static_cast<Sheet *>(memory);
            m_sheet->magic = 0x314b574c;
        }
    }
    close(file);

    connect(effects, &EffectsHandler::mouseChanged, this, [this](const QPointF &to, const QPointF &, Qt::MouseButtons buttons) {
        move(to, buttons);
    });
    connect(effects, &EffectsHandler::windowAdded, this, [this](EffectWindow *w) {
        watch(w);
        lookAround();
    });
    connect(effects, &EffectsHandler::windowClosed, this, [this](EffectWindow *w) {
        m_names.remove(w);
        lookAround();
    });
    connect(effects, &EffectsHandler::stackingOrderChanged, this, &SensesEffect::lookAround);
    connect(effects, &EffectsHandler::desktopChanged, this, &SensesEffect::lookAround);
    for (EffectWindow *w : effects->stackingOrder()) {
        watch(w);
    }
    lookAround();
    move(effects->cursorPos(), Qt::NoButton);
}

SensesEffect::~SensesEffect()
{
    if (m_sheet) {
        munmap(m_sheet, sizeof(Sheet));
    }
}

void SensesEffect::watch(EffectWindow *w)
{
    if (m_names.contains(w)) {
        return;
    }
    m_names.insert(w, m_next++);
    connect(w, &EffectWindow::windowFrameGeometryChanged, this, &SensesEffect::lookAround);
    connect(w, &EffectWindow::minimizedChanged, this, &SensesEffect::lookAround);
    connect(w, &EffectWindow::windowFullScreenChanged, this, &SensesEffect::lookAround);
    connect(w, &EffectWindow::windowDesktopsChanged, this, &SensesEffect::lookAround);
}

void SensesEffect::move(const QPointF &to, Qt::MouseButtons buttons)
{
    if (!m_sheet) {
        return;
    }
    m_sheet->turn.fetch_add(1);
    m_sheet->x = qRound(to.x());
    m_sheet->y = qRound(to.y());
    m_sheet->buttons = int32_t(buttons.toInt());
    m_sheet->turn.fetch_add(1);
}

void SensesEffect::lookAround()
{
    if (!m_sheet) {
        return;
    }
    m_sheet->turn.fetch_add(1);
    int count = 0;
    bool full = false;
    const auto all = effects->stackingOrder();
    for (auto it = all.crbegin(); it != all.crend() && count < Most; ++it) {
        const EffectWindow *w = *it;
        const auto name = m_names.constFind(w);
        if (name == m_names.cend() || w->isDeleted() || w->isMinimized() || !w->isOnCurrentDesktop() || !(w->isNormalWindow() || w->isDialog())) {
            continue;
        }
        const QRectF at = w->frameGeometry();
        // Only the one on top counts, whatever plays behind it.
        full = full || (count == 0 && w->isFullScreen());
        m_sheet->windows[count++] = Place{*name, qRound(at.x()), qRound(at.y()), qRound(at.width()), qRound(at.height())};
    }
    m_sheet->count = count;
    m_sheet->full = full;
    m_sheet->turn.fetch_add(1);
}

KWIN_EFFECT_FACTORY(SensesEffect, "metadata.json")

} // namespace KWin

#include "senses.moc"
