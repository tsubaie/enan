"""Offline synthetic evaluation. The input is the ignored Rust test's stdout."""
import argparse
import hashlib
import json
import pathlib
import re
import time

import numpy as np
import onnxruntime as ort
import sentencepiece as sp
from tokenizers import Tokenizer

HERE = pathlib.Path(__file__).parent


def session(path):
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    return ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])


def translate(folder, texts):
    source = sp.SentencePieceProcessor(model_file=str(folder / "source.spm"))
    target = sp.SentencePieceProcessor(model_file=str(folder / "target.spm"))
    vocabulary = json.loads((folder / "vocab.json").read_text())
    inverse = {v: k for k, v in vocabulary.items()}
    start = json.loads((folder / "config.json").read_text())["decoder_start_token_id"]
    encoder = session(folder / "encoder_model_quantized.onnx")
    decoder = session(folder / "decoder_model_quantized.onnx")
    for text in texts:
        tokens = [vocabulary.get(piece, 1) for piece in source.encode(text, out_type=str)]
        ids = np.array([tokens[:96] + [0]], dtype=np.int64)
        mask = np.ones_like(ids)
        hidden = encoder.run(None, {"input_ids": ids, "attention_mask": mask})[0]
        generated = [start]
        for _ in range(48):
            output = decoder.run(["logits"], {
                "input_ids": np.array([generated], dtype=np.int64),
                "encoder_attention_mask": mask,
                "encoder_hidden_states": hidden,
            })[0]
            token = int(output[0, -1].argmax())
            if token == 0:
                break
            generated.append(token)
        yield target.decode([inverse[token] for token in generated[1:]])


def model(folder, name, embed):
    tokenizer = Tokenizer.from_file(str(folder / "tokenizer.json"))
    tokenizer.enable_padding(pad_id=1)
    tokenizer.enable_truncation(max_length=256)
    runtime = session(folder / name)

    def run(texts):
        batch = tokenizer.encode_batch(texts)
        ids = np.array([item.ids for item in batch], dtype=np.int64)
        mask = np.array([item.attention_mask for item in batch], dtype=np.int64)
        inputs = {"input_ids": ids, "attention_mask": mask}
        if "token_type_ids" in {item.name for item in runtime.get_inputs()}:
            inputs["token_type_ids"] = np.zeros_like(ids)
        result = runtime.run(None, inputs)[0]
        if not embed:
            return result.ravel()
        pooled = (result * mask[:, :, None]).sum(axis=1)
        return pooled / np.linalg.norm(pooled, axis=1, keepdims=True)

    return run


def terms(text):
    return set(re.findall(r"[^\W_]+", text.casefold()))


def read_fixture(path):
    docs, queries = {}, []
    for line in path.read_text().splitlines():
        if line.startswith("FIXTURE "):
            key, text = json.loads(line[8:])
            if key.startswith("X"):
                raise ValueError("unexpected restricted fixture")
            docs[key] = re.sub(r"\S+@\S+", "", text)
        if line.startswith("EVAL "):
            row = json.loads(line[5:])
            if row["mode"] == "keyword" and row["case"].startswith("B"):
                queries.append((row["case"], row["query"], row["target"]))
    if len(docs) != 22:
        raise ValueError("expected the complete public fixture")
    return docs, queries


def evaluate(docs, queries, embed, rank, aliases, split):
    passages = []
    for key, text in sorted(docs.items()):
        title, *body = text.strip().splitlines()
        parts = [p for p in body if p and not p.startswith("paragraph ")]
        passages.extend((key, title + " " + passage) for passage in parts or [""])
    vectors = embed(["passage: " + text for _, text in passages])
    for case, query, target in queries:
        started = time.perf_counter()
        scores = vectors @ embed(["query: " + query])[0]
        best = {}
        for (key, text), score in zip(passages, scores):
            if key not in best or score > best[key][0]:
                best[key] = (float(score), text)
        ordered = sorted(best, key=lambda k: -best[k][0])
        ms = (time.perf_counter() - started) * 1000
        direct = [k for k in ordered if terms(query) <= terms(docs[k])]
        alias = [k for k in ordered if terms(query) <= terms(aliases[k]) and k not in direct]
        for use_alias in [False, True]:
            pool = list(dict.fromkeys(direct + (alias if use_alias else []) + ordered))
            for size in [25, 50, 100]:
                candidates = pool[:size]
                started = time.perf_counter()
                logits = rank([(query, best[key][1]) for key in candidates])
                elapsed = (time.perf_counter() - started) * 1000
                ranked = sorted(zip(candidates, logits), key=lambda pair: -pair[1])
                print(json.dumps(dict(split=split, case=case, query=query, target=target,
                    alias=use_alias, size=size, direct=direct, aliases=alias, candidates=candidates,
                    cosine={key: best[key][0] for key in candidates},
                    reranked=[(k, float(score)) for k, score in ranked],
                    retrieval_ms=ms, rank_ms=elapsed), ensure_ascii=False))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("fixture", type=pathlib.Path)
    parser.add_argument("models", type=pathlib.Path)
    args = parser.parse_args()
    docs, queries = read_fixture(args.fixture)
    held = json.loads((HERE / "held_out.json").read_text())
    held_docs = {f"H{i}": row[0] for i, row in enumerate(held)}
    held_queries = [(f"H{i}", q, f"H{i}") for i, row in enumerate(held) for q in row[1:]]
    held_queries.extend(("negative", q, "-") for q in [
        "coral bleaching", "مراقبة النجوم", "sourdough starter", "زراعة الزيتون",
        "optical microscope", "العلاج الطبيعي", "mountain climbing", "تربية الخيول"])
    held_queries.extend(("negative", q, "-") for q in [
        "marine fossils", "تضاريس القمر", "orchid pollination", "أسماء الكواكب",
        "concert violin", "حساء العدس", "snowshoe trails", "شجرة التفاح",
        "volcanic ash cloud", "فنون النحت", "whale migration", "وصفات الحلوى"])
    # Cross the largest candidate boundary with distinct, comparable workplace records.
    distractors = {f"DIST{i}-{j}": f"{area} {topic}"
                   for i, area in enumerate(["Regional", "Municipal", "Central", "Field", "Branch",
                                             "الإدارة", "الشركة", "اللجنة", "الوحدة", "المؤسسة"])
                   for j, topic in enumerate(
                       ["equipment transfer", "quarterly audit", "vacation schedule", "employee training",
                        "supplier onboarding", "lease amendments", "payment approvals", "facility repairs",
                        "vendor complaints", "network monitoring"] if i < 5 else
                       ["وتسليم الأجهزة", "وتقرير المراجعة", "وجدول الإجازات", "وتدريب الموظفين",
                        "وتسجيل الموردين", "وتعديل العقود", "واعتماد الصرف", "وصيانة المرافق",
                        "وشكاوى الموردين", "ومراقبة الشبكة"])}
    aliases = {}
    corpus = docs | held_docs | distractors
    for direction in ["en-ar", "ar-en"]:
        selected = {k: text for k, text in corpus.items()
                    if bool(re.search("[ء-ي]", text)) == (direction == "ar-en")}
        started = time.perf_counter()
        for key, alias in zip(selected, translate(args.models / direction, selected.values())):
            aliases[key] = alias
            print(json.dumps(dict(key=key, source_hash=hashlib.sha256(selected[key].encode()).hexdigest(),
                model=direction, alias=alias), ensure_ascii=False))
        print(json.dumps(dict(model=direction, indexing_ms=(time.perf_counter() - started)*1000)))
    embed = model(args.models / "embed", "model_qint8_avx512_vnni.onnx", True)
    rank = model(args.models / "rank", "model_quint8_avx2.onnx", False)
    evaluate(docs | distractors, queries, embed, rank, aliases, "tuning")
    evaluate(held_docs | distractors, held_queries, embed, rank, aliases, "held-out")


if __name__ == "__main__":
    main()
