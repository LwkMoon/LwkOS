/*
    SPDX-License-Identifier: GPL-2.0-or-later
*/

#pragma once

#include "effect/effect.h"

#include <QHash>
#include <QPointF>
#include <atomic>
#include <chrono>
#include <cstdint>

namespace KWin
{

class EffectWindow;

/**
 * What the buddy can feel: the cursor and the edges of the windows, but no
 * titles and no contents. And how smooth a game runs, for the notch. It lies in a small file in memory that only the user
 * can read, so he can look as often as he likes without waking KWin.
 *
 * It also tells the desktop when something is dragged while Ctrl is down, for the ring at the cursor.
 */
class SensesEffect : public Effect
{
    Q_OBJECT

public:
    SensesEffect();
    ~SensesEffect() override;

    /// It never draws anything.
    bool isActive() const override
    {
        return false;
    }

private:
    static constexpr int Most = 64;
    static constexpr int Gaps = 256;

    struct Place
    {
        int32_t id, x, y, width, height;
    };
    struct Sheet
    {
        int32_t magic;
        /// Odd while it is being written.
        std::atomic<uint32_t> turn;
        int32_t x, y;
        int32_t buttons;
        /// A window fills the whole screen.
        int32_t full;
        int32_t count;
        /// From the top down.
        Place windows[Most];
        /// How many pictures the window in front has shown while it fills the screen.
        std::atomic<uint32_t> frames;
        /// How long each of the last ones took to come, in microseconds.
        uint32_t gaps[Gaps];
    };
    static_assert(sizeof(Sheet) == 28 + Most * 20 + 4 + Gaps * 4);

    void watch(EffectWindow *w);
    void lookAround();
    void move(const QPointF &to, Qt::MouseButtons buttons);
    void frame(const EffectWindow *w);
    void ring(const QPointF &at, Qt::MouseButtons buttons, Qt::KeyboardModifiers keys);

    Sheet *m_sheet = nullptr;
    QHash<const EffectWindow *, int32_t> m_names;
    int32_t m_next = 1;
    /// Who fills the screen. Only ever compared, it may be gone.
    const void *m_front = nullptr;
    std::chrono::steady_clock::time_point m_last;
    /// The desktop was told that files are dragged with Ctrl.
    bool m_rung = false;
    /// Ctrl has not been up since then.
    bool m_held = false;
};

} // namespace KWin
