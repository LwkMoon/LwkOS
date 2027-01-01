// The two things he needs a small network for: whose voice this is, and a voice of his own.
// Everything stays on this PC. The sound comes in through a pipe and is not kept.
//
//   lwk-voice who MODEL                       16 kHz, 16 bit, one channel in. One line of numbers out.
//   lwk-voice say MODEL NOISE LENGTH WIDTH PITCH CALM    Each line in: the numbers of the sounds of a sentence.
//                                                        Out: how many samples, and then the samples, 16 bit, 22050 Hz.
//                                                        CALM is how many decibels the high sounds are turned down.
#include <algorithm>
#include <cmath>
#include <complex>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <numeric>
#include <onnxruntime_cxx_api.h>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

namespace
{
constexpr int Rate = 16000, Frame = 400, Step = 160, Bins = 80, Points = 512;
const double Pi = std::acos(-1.0);

void fourier(std::vector<std::complex<double>> &a)
{
    const size_t n = a.size();
    for (size_t i = 1, j = 0; i < n; i++) {
        size_t bit = n >> 1;
        for (; j & bit; bit >>= 1) {
            j ^= bit;
        }
        j ^= bit;
        if (i < j) {
            std::swap(a[i], a[j]);
        }
    }
    for (size_t len = 2; len <= n; len <<= 1) {
        const std::complex<double> turn = std::polar(1.0, -2 * Pi / double(len));
        for (size_t i = 0; i < n; i += len) {
            std::complex<double> w = 1;
            for (size_t k = 0; k < len / 2; k++, w *= turn) {
                const auto u = a[i + k], v = a[i + k + len / 2] * w;
                a[i + k] = u + v;
                a[i + k + len / 2] = u - v;
            }
        }
    }
}

double mel(double hertz)
{
    return 1127.0 * std::log(1.0 + hertz / 700.0);
}

// How loud each of 80 bands is, a hundred times a second, without what stays the same all the time.
std::vector<float> bands(const std::vector<int16_t> &sound, int64_t &frames)
{
    frames = sound.size() < Frame ? 0 : 1 + int64_t(sound.size() - Frame) / Step;
    std::vector<float> out(size_t(frames) * Bins);
    std::vector<double> window(Frame);
    for (int i = 0; i < Frame; i++) {
        window[i] = 0.54 - 0.46 * std::cos(2 * Pi * i / (Frame - 1));
    }
    const double low = mel(20), wide = (mel(Rate / 2.0) - low) / (Bins + 1);
    std::vector<double> at(Points / 2);
    for (int i = 0; i < Points / 2; i++) {
        at[i] = (mel(double(i) * Rate / Points) - low) / wide;
    }
    for (int64_t f = 0; f < frames; f++) {
        std::vector<double> x(sound.begin() + f * Step, sound.begin() + f * Step + Frame);
        const double middle = std::accumulate(x.begin(), x.end(), 0.0) / Frame;
        for (double &v : x) {
            v -= middle;
        }
        for (int i = Frame - 1; i > 0; i--) {
            x[i] -= 0.97 * x[i - 1];
        }
        x[0] -= 0.97 * x[0];
        std::vector<std::complex<double>> a(Points);
        for (int i = 0; i < Frame; i++) {
            a[i] = x[i] * window[i];
        }
        fourier(a);
        std::vector<double> sum(Bins);
        for (int i = 0; i < Points / 2; i++) {
            const int left = int(std::floor(at[i]));
            const double part = at[i] - left, power = std::norm(a[i]);
            if (left >= 1 && left <= Bins) {
                sum[left - 1] += power * (1 - part);
            }
            if (left >= 0 && left < Bins) {
                sum[left] += power * part;
            }
        }
        for (int b = 0; b < Bins; b++) {
            out[f * Bins + b] = float(std::log(std::max(sum[b], 1.1920929e-7)));
        }
    }
    for (int b = 0; b < Bins; b++) {
        double middle = 0;
        for (int64_t f = 0; f < frames; f++) {
            middle += out[f * Bins + b];
        }
        middle /= double(std::max<int64_t>(frames, 1));
        for (int64_t f = 0; f < frames; f++) {
            out[f * Bins + b] -= float(middle);
        }
    }
    return out;
}

Ort::Session open(Ort::Env &env, const char *model)
{
    Ort::SessionOptions how;
    how.SetIntraOpNumThreads(int(std::clamp(std::thread::hardware_concurrency(), 1u, 4u)));
    how.SetGraphOptimizationLevel(GraphOptimizationLevel::ORT_ENABLE_ALL);
    return Ort::Session(env, model, how);
}

int who(const char *model)
{
    std::vector<int16_t> sound;
    int16_t part[4096];
    for (size_t n; (n = fread(part, 2, 4096, stdin)) > 0;) {
        sound.insert(sound.end(), part, part + n);
    }
    int64_t frames = 0;
    std::vector<float> in = bands(sound, frames);
    if (frames < 20) {
        return 3;
    }
    Ort::Env env(ORT_LOGGING_LEVEL_ERROR);
    Ort::Session net = open(env, model);
    Ort::AllocatorWithDefaultOptions memory;
    const auto from = net.GetInputNameAllocated(0, memory), to = net.GetOutputNameAllocated(net.GetOutputCount() - 1, memory);
    const char *ins[] = {from.get()}, *outs[] = {to.get()};
    const int64_t shape[] = {1, frames, Bins};
    const auto place = Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault);
    Ort::Value feats = Ort::Value::CreateTensor<float>(place, in.data(), in.size(), shape, 3);
    auto answer = net.Run(Ort::RunOptions{}, ins, &feats, 1, outs, 1);
    const size_t n = answer[0].GetTensorTypeAndShapeInfo().GetElementCount();
    const float *v = answer[0].GetTensorData<float>();
    const double length = std::sqrt(std::inner_product(v, v + n, v, 0.0));
    for (size_t i = 0; i < n; i++) {
        printf("%.5f ", v[i] / std::max(length, 1e-9));
    }
    puts("");
    return 0;
}

// ---- A sound that is nice to the ear ------------------------------------------

constexpr double Out = 22050;

// The usual filter of two steps, the one everybody takes from the audio cookbook.
struct Filter {
    double b0, b1, b2, a1, a2, x1 = 0, x2 = 0, y1 = 0, y2 = 0;

    static Filter low(double hertz, double q = 0.7071)
    {
        const double w = 2 * Pi * hertz / Out, a = std::sin(w) / (2 * q), c = std::cos(w), n = 1 + a;
        return {(1 - c) / 2 / n, (1 - c) / n, (1 - c) / 2 / n, -2 * c / n, (1 - a) / n};
    }

    static Filter high(double hertz, double q = 0.7071)
    {
        const double w = 2 * Pi * hertz / Out, a = std::sin(w) / (2 * q), c = std::cos(w), n = 1 + a;
        return {(1 + c) / 2 / n, -(1 + c) / n, (1 + c) / 2 / n, -2 * c / n, (1 - a) / n};
    }

    // Everything above this gets quieter by so many decibels.
    static Filter calm(double hertz, double decibels)
    {
        const double g = std::pow(10, -decibels / 40), w = 2 * Pi * hertz / Out, c = std::cos(w), s = std::sin(w) * std::sqrt(2 * g);
        const double n = (g + 1) - (g - 1) * c + s;
        return {g * ((g + 1) + (g - 1) * c + s) / n, -2 * g * ((g - 1) + (g + 1) * c) / n, g * ((g + 1) + (g - 1) * c - s) / n,
                2 * ((g - 1) - (g + 1) * c) / n, ((g + 1) - (g - 1) * c - s) / n};
    }

    double operator()(double x)
    {
        const double y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1, x1 = x, y2 = y1, y1 = y;
        return y;
    }
};

// How loud it is while somebody speaks. The silence in between does not count.
double loudness(const std::vector<double> &v)
{
    const size_t piece = size_t(Out / 50);
    std::vector<double> parts;
    for (size_t i = 0; i + piece <= v.size(); i += piece) {
        parts.push_back(std::inner_product(v.begin() + i, v.begin() + i + piece, v.begin() + i, 0.0) / double(piece));
    }
    const double most = parts.empty() ? 0 : *std::max_element(parts.begin(), parts.end());
    double sum = 0, n = 0;
    for (const double p : parts) {
        if (p > most * 0.01) {
            sum += p, n++;
        }
    }
    return n > 0 ? std::sqrt(sum / n) : 0;
}

// Higher or lower, and then soft: no rumble, no hiss, no sharp s, never sudden and never loud.
std::vector<int16_t> soften(const float *v, size_t many, double pitch, double calm)
{
    // What is too high for the ear's comfort goes first, or it would come back as a whistle.
    Filter hiss = Filter::low(7000 / pitch), quieter = Filter::low(7000 / pitch);
    std::vector<double> raw(v, v + many);
    for (double &s : raw) {
        s = quieter(hiss(s));
    }
    std::vector<double> x(size_t(double(many) / pitch));
    for (size_t i = 0; i < x.size(); i++) {
        const double at = double(i) * pitch;
        const size_t k = size_t(at);
        const double f = at - double(k);
        const auto p = [&](int64_t j) { return raw[size_t(std::clamp<int64_t>(int64_t(k) + j, 0, int64_t(many) - 1))]; };
        const double a = p(-1), b = p(0), c = p(1), d = p(2);
        x[i] = b + 0.5 * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a)));
    }
    Filter rumble = Filter::high(85), shelf = Filter::calm(3200, calm);
    for (double &s : x) {
        s = shelf(rumble(s));
    }
    const double level = loudness(x);
    if (level < 1e-6) {
        return std::vector<int16_t>(x.size());
    }
    // Every voice comes out equally loud, and well below everything else on the PC.
    const double gain = 0.07 / level;
    // Split in two that add up to the whole again, so that only the sharp part is held back.
    Filter sharp = Filter::high(4200), sharper = sharp, round = Filter::low(4200), rounder = round;
    const double fast = std::exp(-1 / (Out * 0.001)), slow = std::exp(-1 / (Out * 0.06));
    // The calmer, the earlier a sharp s is caught.
    double hissing = 0;
    const double most = 0.09 * std::pow(10, -calm / 10);
    std::vector<int16_t> out(x.size());
    const size_t edge = std::min(x.size() / 2, size_t(Out * 0.012));
    for (size_t i = 0; i < x.size(); i++) {
        const double in = x[i] * gain, high = sharper(sharp(in)), now = std::abs(high);
        hissing = now > hissing ? now + (hissing - now) * fast : now + (hissing - now) * slow;
        double s = rounder(round(in)) + high * std::min(1.0, most / std::max(hissing, 1e-9));
        // Peaks are bent, not cut.
        s = 0.3 * std::tanh(s / 0.3);
        const size_t rim = std::min(i, x.size() - 1 - i);
        out[i] = int16_t(std::lround(s * (rim < edge ? double(rim) / double(edge) : 1.0) * 32767));
    }
    return out;
}

int say(const char *model, float noise, float length, float width, double pitch, double calm)
{
    Ort::Env env(ORT_LOGGING_LEVEL_ERROR);
    Ort::Session net = open(env, model);
    const auto place = Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault);
    for (std::string line; std::getline(std::cin, line);) {
        std::istringstream words(line);
        std::vector<int64_t> ids;
        for (int64_t id; words >> id;) {
            ids.push_back(id);
        }
        uint32_t n = 0;
        if (ids.empty()) {
            fwrite(&n, 4, 1, stdout);
            fflush(stdout);
            continue;
        }
        int64_t many = int64_t(ids.size()), first = 0;
        float scales[] = {noise, length, width};
        const int64_t flat[] = {1, many}, one[] = {1}, three[] = {3};
        std::vector<Ort::Value> in;
        in.push_back(Ort::Value::CreateTensor<int64_t>(place, ids.data(), ids.size(), flat, 2));
        in.push_back(Ort::Value::CreateTensor<int64_t>(place, &many, 1, one, 1));
        in.push_back(Ort::Value::CreateTensor<float>(place, scales, 3, three, 1));
        if (net.GetInputCount() > 3) {
            in.push_back(Ort::Value::CreateTensor<int64_t>(place, &first, 1, one, 1));
        }
        const char *ins[] = {"input", "input_lengths", "scales", "sid"}, *outs[] = {"output"};
        auto answer = net.Run(Ort::RunOptions{}, ins, in.data(), in.size(), outs, 1);
        const std::vector<int16_t> sound = soften(answer[0].GetTensorData<float>(), answer[0].GetTensorTypeAndShapeInfo().GetElementCount(), pitch, calm);
        n = uint32_t(sound.size());
        fwrite(&n, 4, 1, stdout);
        fwrite(sound.data(), 2, n, stdout);
        fflush(stdout);
    }
    return 0;
}
}

int main(int argc, char **argv)
{
    try {
        const std::string what = argc > 2 ? argv[1] : "";
        if (what == "who") {
            return who(argv[2]);
        }
        if (what == "say" && argc == 8) {
            return say(argv[2], strtof(argv[3], nullptr), strtof(argv[4], nullptr), strtof(argv[5], nullptr), std::clamp(strtod(argv[6], nullptr), 0.5, 2.0), std::clamp(strtod(argv[7], nullptr), 0.0, 12.0));
        }
    } catch (const std::exception &e) {
        fprintf(stderr, "%s\n", e.what());
        return 1;
    }
    fputs("lwk-voice who MODEL, or lwk-voice say MODEL NOISE LENGTH WIDTH PITCH CALM\n", stderr);
    return 2;
}
