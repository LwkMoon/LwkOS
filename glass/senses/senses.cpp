/*
    SPDX-License-Identifier: GPL-2.0-or-later
*/

#include "senses.h"

#include "effect/effecthandler.h"
#include "effect/effectwindow.h"
#include "core/output.h"
#include "wayland/seat.h"
#include "wayland_server.h"

#include <QFile>
#include <QStandardPaths>
#include <algorithm>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

namespace KWin
{

/// Says a word to LwkShell, like `lwk` does.
static void tell(const QByteArray &word)
{
    const QByteArray path = QFile::encodeName(QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + QStringLiteral("/lwkshell.sock"));
    sockaddr_un at{};
    at.sun_family = AF_UNIX;
    if (path.size() >= qsizetype(sizeof(at.sun_path))) {
        return;
    }
    std::copy(path.cbegin(), path.cend(), at.sun_path);
    const int line = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    if (line < 0) {
        return;
    }
    // If nobody listens, nobody needs it. The window manager never waits for that.
    if (connect(line, reinterpret_cast<const sockaddr *>(&at), sizeof(at)) == 0) {
        [[maybe_unused]] const ssize_t sent = send(line, word.constData(), word.size(), MSG_NOSIGNAL | MSG_DONTWAIT);
    }
    close(line);
}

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

    connect(effects, &EffectsHandler::mouseChanged, this, [this](const QPointF &to, const QPointF &, Qt::MouseButtons buttons, Qt::MouseButtons, Qt::KeyboardModifiers keys) {
        move(to, buttons);
        ring(to, buttons, keys);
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
    connect(w, &EffectWindow::windowDamaged, this, &SensesEffect::frame);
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

void SensesEffect::ring(const QPointF &at, Qt::MouseButtons buttons, Qt::KeyboardModifiers keys)
{
    const bool ctrl = keys & Qt::ControlModifier;
    if (!m_rung && (!ctrl || m_held) && buttons == Qt::NoButton) {
        // Nearly always.
        m_held = m_held && ctrl;
        return;
    }
    auto server = waylandServer();
    const bool drags = (buttons & Qt::LeftButton) && server && server->seat() && server->seat()->isDragPointer();
    if (m_rung && !drags) {
        m_rung = false;
        tell(QByteArrayLiteral("ring off"));
    }
    if (drags && ctrl && !m_held) {
        if (const Output *screen = effects->screenAt(at.toPoint())) {
            const QRect all = screen->geometry();
            tell(QStringLiteral("ring %1 %2 %3 %4 %5").arg(screen->name()).arg(qRound(at.x()) - all.x()).arg(qRound(at.y()) - all.y()).arg(all.width()).arg(all.height()).toUtf8());
            m_rung = true;
        }
        // Only once each time it is pressed.
        m_held = true;
    } else if (!ctrl) {
        m_held = false;
    }
}

void SensesEffect::lookAround()
{
    if (!m_sheet) {
        return;
    }
    m_sheet->turn.fetch_add(1);
    int count = 0;
    const void *front = nullptr;
    const auto all = effects->stackingOrder();
    for (auto it = all.crbegin(); it != all.crend() && count < Most; ++it) {
        const EffectWindow *w = *it;
        const auto name = m_names.constFind(w);
        if (name == m_names.cend() || w->isDeleted() || w->isMinimized() || !w->isOnCurrentDesktop() || !(w->isNormalWindow() || w->isDialog())) {
            continue;
        }
        const QRectF at = w->frameGeometry();
        // Only the one on top counts, whatever plays behind it.
        if (count == 0 && w->isFullScreen()) {
            front = w;
        }
        m_sheet->windows[count++] = Place{*name, qRound(at.x()), qRound(at.y()), qRound(at.width()), qRound(at.height())};
    }
    m_sheet->count = count;
    m_sheet->full = front != nullptr;
    m_sheet->turn.fetch_add(1);
    if (front != m_front) {
        m_front = front;
        m_last = {};
    }
}

void SensesEffect::frame(const EffectWindow *w)
{
    if (!m_sheet || w != m_front) {
        return;
    }
    const auto now = std::chrono::steady_clock::now();
    const bool first = m_last == std::chrono::steady_clock::time_point{};
    const auto gap = std::chrono::duration_cast<std::chrono::microseconds>(now - m_last).count();
    // A window can be made of several parts, which all tell on their own.
    if (!first && gap < 1000) {
        return;
    }
    m_last = now;
    const uint32_t n = m_sheet->frames.load(std::memory_order_relaxed);
    m_sheet->gaps[n % Gaps] = first ? 0 : uint32_t(std::min<long long>(gap, 10'000'000));
    m_sheet->frames.store(n + 1, std::memory_order_release);
}

KWIN_EFFECT_FACTORY(SensesEffect, "metadata.json")

} // namespace KWin

#include "senses.moc"
