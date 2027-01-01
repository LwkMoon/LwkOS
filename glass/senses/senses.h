/*
    SPDX-License-Identifier: GPL-2.0-or-later
*/

#pragma once

#include "effect/effect.h"

#include <QHash>
#include <QPointF>
#include <atomic>
#include <cstdint>

namespace KWin
{

class EffectWindow;

/**
 * What the buddy can feel: the cursor and the edges of the windows, but no
 * titles and no contents. It lies in a small file in memory that only the user
 * can read, so he can look as often as he likes without waking KWin.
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
    };
    static_assert(sizeof(Sheet) == 28 + Most * 20);

    void watch(EffectWindow *w);
    void lookAround();
    void move(const QPointF &to, Qt::MouseButtons buttons);

    Sheet *m_sheet = nullptr;
    QHash<const EffectWindow *, int32_t> m_names;
    int32_t m_next = 1;
};

} // namespace KWin
