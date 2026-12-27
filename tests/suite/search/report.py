"""Fit on tuning queries only. Evaluate held-out targets by query direction."""
import csv
import json
import statistics
import sys


def select(row, threshold, rerank):
    scores = dict(row["reranked"]) if rerank else row["cosine"]
    ordered = sorted(scores, key=lambda k: -scores[k])
    matches = [key for key in ordered if scores[key] >= threshold]
    pinned = row["direct"] + (row["aliases"] if row["alias"] else [])
    return list(dict.fromkeys(pinned + matches))[:5]


def fit(rows, rerank):
    thresholds = {score for row in rows for score in (
        dict(row["reranked"]) if rerank else row["cosine"]).values()}
    def objective(cutoff):
        success = 0
        noise = 0
        for row in rows:
            picks = select(row, cutoff, rerank)
            success += row["target"] in picks if row["target"] != "-" else not picks
            noise += len(picks) - int(row["target"] in picks)
        return success, -noise, cutoff
    return max(thresholds, key=objective)


def report(rows, threshold, rerank):
    positive = [r for r in rows if r["target"] != "-"]
    negative = [r for r in rows if r["target"] == "-"]
    print("cutoff", round(threshold, 5), "empty", sum(not select(r, threshold, rerank) for r in negative), "/", len(negative))
    empty = sum(not select(r, threshold, rerank) for r in negative)
    counts = []
    for direction in ["ar", "en"]:
        group = [r for r in positive if any("ء" <= c <= "ي" for c in r["query"]) == (direction == "ar")]
        results = [select(r, threshold, rerank) for r in group]
        ranks = [picks.index(r["target"]) + 1 if r["target"] in picks else 0 for r, picks in zip(group, results)]
        counts.append((sum(rank > 0 for rank in ranks),len(group)))
        print(direction, "top3", sum(0 < rank <= 3 for rank in ranks), "top5", sum(rank > 0 for rank in ranks),
              "/", len(group), "MRR", round(statistics.mean(1/rank if rank else 0 for rank in ranks), 3))
    durations = sorted(r["retrieval_ms"] + (r["rank_ms"] if rerank else 0) for r in rows)
    p95 = round(durations[(len(durations)*95+99)//100-1], 1)
    print("p95_ms", p95)
    return counts, empty, len(negative), p95


def pool_check():
    # Scripted ranker. A record outside the submitted batch cannot be recovered.
    for position in (26, 51):
        candidates = [f"N{i}" for i in range(1, 101)]
        candidates.insert(position - 1, "target")
        for size in (25, 50, 100):
            batch = candidates[:size]
            result = sorted(batch, key=lambda key: key != "target")
            found = "target" in result[:3]
            assert found == (position <= size)
            print("B18 position", position, "pool", size, "admitted", "target" in batch, "top3", found)


if __name__ == "__main__":
    pool_check()
    rows = [json.loads(line) for line in open(sys.argv[1])]
    qualified = []
    for size in [25, 50, 100]:
        print("pool", size)
        for aliases in [False, True]:
            group = [r for r in rows if r.get("size") == size and r["alias"] == aliases]
            tuning = [r for r in group if r["split"] == "tuning"]
            held = [r for r in group if r["split"] == "held-out"]
            positives = [r for r in held if r["target"] != "-"]
            print("admitted", sum(r["target"] in r["candidates"] for r in positives), "/", len(positives))
            for rerank in [False, True]:
                print("aliases", aliases, "rerank", rerank)
                cutoff = fit(tuning, rerank)
                report(tuning, cutoff, rerank)
                directions, empty, negatives, p95 = report(held, cutoff, rerank)
                passed = (negatives >= 20 and empty >= 0.95 * negatives and p95 < 400
                          and all(n >= 20 and hits >= 0.90 * n for hits, n in directions))
                if passed:
                    qualified.append((size, aliases, rerank))
                if "--csv" in sys.argv:
                    writer = csv.writer(sys.stdout, lineterminator="\n")
                    admitted = sum(r["target"] in r["candidates"] for r in positives)
                    writer.writerow(["RESULT", size, aliases, rerank, round(cutoff, 5), admitted,
                                     *(hits for hits, _ in directions), empty, p95, passed])
    print("Quality and local inference checks passed for", qualified)
    if "--qualify" in sys.argv and not qualified:
        sys.exit("No configuration qualified")
