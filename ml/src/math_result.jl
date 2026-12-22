# Maths result v1 and the inkcommons-math InkML annotation. See
# docs/spec/math-result.md. Offsets stay zero-based and half-open; the stop
# fields correspond to JSON "end". The LaTeX and MathML writers mirror
# crates/math; eval/fixtures/math-layouts.json keeps them in step.
const MATH_RESULT_VERSION = UInt32(1)
const MATH_VOCABULARY = "inkcommons-math/1"
# Vocabularies a result may declare, oldest first, with their symbol counts:
# v2 (ADR 0039) appends 64 symbols to v1 (55, then 9 by its amendment 1).
const MATH_VOCABULARIES = ("inkcommons-math/1" => 118, "inkcommons-math/2" => 182)
const MATH_ANNOTATION_VERSION = UInt32(1)
const MATH_MAX_DEPTH = 32
const MATHML_NAMESPACE = "http://www.w3.org/1998/Math/MathML"

# Vocabulary v2 in its fixed order (v1 is the first 118 entries):
# label => (Unicode text, MathML token).
const MATH_SYMBOLS = let
    table = Pair{String,Tuple{String,String}}[]
    for c in '0':'9'
        push!(table, string(c) => (string(c), "mn"))
    end
    for c in Iterators.flatten(('a':'z', 'A':'Z'))
        push!(table, string(c) => (string(c), "mi"))
    end
    greek = ["alpha" => "α", "beta" => "β", "gamma" => "γ", "delta" => "δ", "epsilon" => "ε",
             "theta" => "θ", "lambda" => "λ", "mu" => "μ", "pi" => "π", "rho" => "ρ",
             "sigma" => "σ", "tau" => "τ", "phi" => "φ", "omega" => "ω", "Delta" => "Δ",
             "Sigma" => "Σ", "Pi" => "Π", "Omega" => "Ω"]
    for (name, text) in greek
        push!(table, "\\" * name => (text, "mi"))
    end
    operators = ["+" => "+", "-" => "−", "\\pm" => "±", "\\times" => "×", "\\div" => "÷",
                 "\\cdot" => "·", "/" => "/", "!" => "!", "'" => "′", "=" => "=", "\\neq" => "≠",
                 "<" => "<", ">" => ">", "\\leq" => "≤", "\\geq" => "≥", "\\approx" => "≈",
                 "\\to" => "→", "(" => "(", ")" => ")", "[" => "[", "]" => "]", "\\{" => "{",
                 "\\}" => "}", "|" => "|", "\\sqrt" => "√", "\\sum" => "∑", "\\prod" => "∏",
                 "\\int" => "∫"]
    for (label, text) in operators
        push!(table, label => (text, "mo"))
    end
    for (label, text) in ["\\lim" => "lim", "\\infty" => "∞", "\\sin" => "sin", "\\cos" => "cos",
                          "\\tan" => "tan", "\\log" => "log", "\\ln" => "ln", "\\exp" => "exp"]
        push!(table, label => (text, "mi"))
    end
    push!(table, "," => (",", "mo"), "." => (".", "mo"))
    # v2 (ADR 0039), in the order of crates/math.
    v2 = ["\\overrightarrow" => ("→", "mo"), "\\overleftarrow" => ("←", "mo"),
          "\\lVert" => ("‖", "mo"), "\\rVert" => ("‖", "mo"), "\\wedge" => ("∧", "mo"),
          "\\perp" => ("⊥", "mo"), "\\imath" => ("ı", "mi"), "\\jmath" => ("ȷ", "mi"),
          ";" => (";", "mo"), "\\Rightarrow" => ("⇒", "mo"), "\\Leftarrow" => ("⇐", "mo"),
          "\\Leftrightarrow" => ("⇔", "mo"), "\\leftarrow" => ("←", "mo"),
          "\\leftrightarrow" => ("↔", "mo"), "\\exists" => ("∃", "mo"), "\\nexists" => ("∄", "mo"),
          "\\forall" => ("∀", "mo"), "\\neg" => ("¬", "mo"), "\\in" => ("∈", "mo"),
          "\\notin" => ("∉", "mo"), "\\ni" => ("∋", "mo"), "\\not\\ni" => ("∌", "mo"),
          "\\cup" => ("∪", "mo"), "\\cap" => ("∩", "mo"), "\\subset" => ("⊂", "mo"),
          "\\subseteq" => ("⊆", "mo"), "\\complement" => ("∁", "mo"), "\\overline" => ("‾", "mo"),
          "\\underline" => ("_", "mo"), "\\partial" => ("∂", "mi"), "\\iint" => ("∬", "mo"),
          "\\arcsin" => ("arcsin", "mi"), "\\arccos" => ("arccos", "mi"),
          "\\arctan" => ("arctan", "mi"), ":" => (":", "mo")]
    append!(table, v2)
    greek2 = ["zeta" => "ζ", "eta" => "η", "iota" => "ι", "kappa" => "κ", "nu" => "ν", "xi" => "ξ",
              "upsilon" => "υ", "chi" => "χ", "psi" => "ψ", "vartheta" => "ϑ", "varpi" => "ϖ",
              "varrho" => "ϱ", "varsigma" => "ς", "Gamma" => "Γ", "Theta" => "Θ", "Lambda" => "Λ",
              "Xi" => "Ξ", "Upsilon" => "Υ", "Phi" => "Φ", "Psi" => "Ψ"]
    for (name, text) in greek2
        push!(table, "\\" * name => (text, "mi"))
    end
    # ADR 0039, amendment 1: number sets, ℓ, the asterisk and arg.
    append!(table, ["\\mathbb{N}" => ("ℕ", "mi"), "\\mathbb{Z}" => ("ℤ", "mi"),
                    "\\mathbb{D}" => ("𝔻", "mi"), "\\mathbb{Q}" => ("ℚ", "mi"),
                    "\\mathbb{R}" => ("ℝ", "mi"), "\\mathbb{C}" => ("ℂ", "mi"),
                    "\\ell" => ("ℓ", "mi"), "*" => ("*", "mo"), "\\arg" => ("arg", "mi")])
    table
end
const MATH_LABELS = Dict(MATH_SYMBOLS)
# Position of each label in the vocabulary, one-based.
const MATH_LABEL_INDEX = Dict(first(p) => k for (k, p) in enumerate(MATH_SYMBOLS))
# v2 decorations and the relation to the group they decorate.
const MATH_DECORATIONS = Dict("\\overrightarrow" => "Below", "\\overleftarrow" => "Below",
                              "\\overline" => "Below", "\\underline" => "Above")
const MATH_INTEGRALS = ("\\int", "\\iint")

"""Whether `label` is in the vocabulary named `vocabulary`."""
function math_label_in(label, vocabulary = last(MATH_VOCABULARIES)[1])
    count = Dict(MATH_VOCABULARIES)[vocabulary]
    return get(MATH_LABEL_INDEX, label, typemax(Int)) <= count
end
const MATH_RELATIONS = ("Right", "Sup", "Sub", "Above", "Below", "Inside")
const MATH_LIMITS = ("\\sum", "\\prod", "\\lim")

struct MathAlternative
    label::String
    score::Float64
end

struct MathSymbol
    label::String
    score::Float64
    ink::Vector{InkRange}
    alternatives::Vector{MathAlternative}
end

struct MathRelation
    parent::UInt32
    child::UInt32
    relation::String
end

struct MathCandidate
    score::Float64
    symbols::Vector{MathSymbol}
    relations::Vector{MathRelation}
    latex::String
    mathml::String
    unassigned::Vector{InkRange}
end

struct MathRecognition
    version::UInt32
    vocabulary::String
    partial::Bool
    model::Model
    candidates::Vector{MathCandidate}
end

struct MathTruthSymbol
    label::String
    ink::Vector{InkRange}
end

struct MathTruth
    symbols::Vector{MathTruthSymbol}
    relations::Vector{MathRelation}
    latex::String
end

struct MathRegion
    strokes::Vector{UInt32}
    truth::Union{Nothing,MathTruth}
    result::Union{Nothing,MathRecognition}
end

struct MathAnnotation
    version::UInt32
    regions::Vector{MathRegion}
end

# Label graphs. `children[i]` maps a relation to the child of symbol i (1-based).

struct MathGraph
    labels::Vector{String}
    children::Vector{Dict{String,Int}}
end

mathfail(message) = throw(ArgumentError(message))

"""Check that labels and relations form a canonical label graph and return it."""
function math_graph(labels::AbstractVector{<:AbstractString}, relations::AbstractVector{MathRelation};
                    vocabulary = last(MATH_VOCABULARIES)[1])
    n = length(labels)
    n > 0 || mathfail("expected at least one symbol")
    length(relations) == n - 1 || mathfail("expected one relation fewer than symbols")
    all(l -> math_label_in(l, vocabulary), labels) || mathfail("label not in the vocabulary")
    children = [Dict{String,Int}() for _ in 1:n]
    has_parent = falses(n)
    for r in relations
        r.relation in MATH_RELATIONS || mathfail("unknown relation")
        parent, child = Int(r.parent) + 1, Int(r.child) + 1
        parent <= n && child <= n || mathfail("relation refers to a missing symbol")
        parent == child && mathfail("a symbol relates to itself")
        has_parent[child] && mathfail("a symbol has two parents")
        has_parent[child] = true
        haskey(children[parent], r.relation) && mathfail("a symbol has two children for one relation")
        children[parent][r.relation] = child
    end
    graph = MathGraph(collect(String, labels), children)
    # Canonical order: the root comes first and a depth-first reading visits
    # 1, 2, … n. Each structural rule is checked on the way.
    has_parent[1] && mathfail("symbols or relations are not in canonical order")
    next = Ref(1)
    read_row(graph, 1, 0, next)
    next[] == n + 1 || mathfail("symbols or relations are not in canonical order")
    return graph
end

# The parts of a symbol in reading order, after checking its relations.
function math_parts(graph::MathGraph, i)
    label = graph.labels[i]
    c = graph.children[i]
    has(r) = haskey(c, r)
    invalid() = mathfail("symbols and relations do not form a valid layout")
    if label == "-" && (has("Above") || has("Below"))
        has("Above") && has("Below") || invalid()
        any(has, ("Sup", "Sub", "Inside")) && invalid()
        return [c["Above"], c["Below"]]
    elseif label == "\\sqrt"
        has("Inside") || invalid()
        has("Below") && invalid()
        return [get(c, r, 0) for r in ("Above", "Inside", "Sub", "Sup")]
    end
    if haskey(MATH_DECORATIONS, label)
        body = MATH_DECORATIONS[label]
        has(body) || invalid()
        any(r -> r != body && has(r), ("Above", "Below", "Inside")) && invalid()
        return [c[body], get(c, "Sub", 0), get(c, "Sup", 0)]
    end
    has("Inside") && invalid()
    limits = label in MATH_LIMITS
    if !limits && !(label in MATH_INTEGRALS)
        (has("Above") || has("Below")) && invalid()
    end
    (has("Sub") && has("Below") || has("Sup") && has("Above")) && invalid()
    # Valid but not canonical: limits as corners, or corners of \int as limits.
    (limits ? (has("Sub") || has("Sup")) : (has("Above") || has("Below"))) &&
        mathfail("symbols or relations are not in canonical order")
    return limits ? [get(c, "Below", 0), get(c, "Above", 0)] : [get(c, "Sub", 0), get(c, "Sup", 0)]
end

function read_row(graph::MathGraph, start, depth, next)
    depth > MATH_MAX_DEPTH && mathfail("nesting too deep")
    i = start
    while i != 0
        i == next[] || mathfail("symbols or relations are not in canonical order")
        next[] += 1
        for child in math_parts(graph, i)
            child == 0 || read_row(graph, child, depth + 1, next)
        end
        i = get(graph.children[i], "Right", 0)
    end
end

# Symbols of the row from `start` and everything below it.
function subtree_count(graph::MathGraph, start)
    return sum(1 + sum((subtree_count(graph, j) for j in math_parts(graph, i) if j != 0); init = 0)
               for i in row_symbols(graph, start))
end

row_symbols(graph::MathGraph, start) = begin
    out = Int[]
    i = start
    while i != 0
        push!(out, i)
        i = get(graph.children[i], "Right", 0)
    end
    out
end

"""Canonical LaTeX of a canonical graph."""
function math_latex(graph::MathGraph)
    out = String[]
    latex_row!(out, graph, 1)
    return join(out, " ")
end

function latex_group!(out, graph, start)
    push!(out, "{")
    latex_row!(out, graph, start)
    push!(out, "}")
end

function latex_scripts!(out, graph, sub, sup)
    sub == 0 || (push!(out, "_"); latex_group!(out, graph, sub))
    sup == 0 || (push!(out, "^"); latex_group!(out, graph, sup))
end

function latex_row!(out, graph, start)
    for i in row_symbols(graph, start)
        latex_node!(out, graph, i)
    end
end

function latex_node!(out, graph, i)
    label = graph.labels[i]
    parts = math_parts(graph, i)
    if label == "-" && length(parts) == 2 && haskey(graph.children[i], "Above")
        push!(out, "\\frac")
        latex_group!(out, graph, parts[1])
        latex_group!(out, graph, parts[2])
    elseif label == "\\sqrt"
        index, radicand, sub, sup = parts
        push!(out, "\\sqrt")
        if index != 0
            push!(out, "[")
            # A closing bracket inside the index must be braced.
            for j in row_symbols(graph, index)
                bracket = graph.labels[j] == "]"
                bracket && push!(out, "{")
                latex_node!(out, graph, j)
                bracket && push!(out, "}")
            end
            push!(out, "]")
        end
        latex_group!(out, graph, radicand)
        latex_scripts!(out, graph, sub, sup)
    elseif haskey(MATH_DECORATIONS, label)
        body, sub, sup = parts
        # One arrow in ink, two spellings: \\vec over one symbol.
        arrow = label == "\\overrightarrow" && subtree_count(graph, body) == 1
        push!(out, arrow ? "\\vec" : label)
        latex_group!(out, graph, body)
        latex_scripts!(out, graph, sub, sup)
    else
        push!(out, label)
        latex_scripts!(out, graph, parts...)
    end
end

"""Presentation MathML of a canonical graph, with data-symbol attributes."""
function math_mathml(graph::MathGraph)
    children = join(mathml_node(graph, i) for i in row_symbols(graph, 1))
    return "<math xmlns=\"$MATHML_NAMESPACE\">$children</math>"
end

function mathml_argument(graph, start)
    elements = [mathml_node(graph, i) for i in row_symbols(graph, start)]
    return length(elements) == 1 ? only(elements) : "<mrow>$(join(elements))</mrow>"
end

mathml_escape(text) = replace(text, "&" => "&amp;", "<" => "&lt;", ">" => "&gt;")

function mathml_node(graph, i)
    label = graph.labels[i]
    id = i - 1
    parts = math_parts(graph, i)
    argument(j) = mathml_argument(graph, j)
    if label == "-" && haskey(graph.children[i], "Above")
        return "<mfrac data-symbol=\"$id\">$(argument(parts[1]))$(argument(parts[2]))</mfrac>"
    elseif label == "\\sqrt"
        index, radicand, sub, sup = parts
        base = index == 0 ?
            "<msqrt data-symbol=\"$id\">$(join(mathml_node(graph, j) for j in row_symbols(graph, radicand)))</msqrt>" :
            "<mroot data-symbol=\"$id\">$(argument(radicand))$(argument(index))</mroot>"
        return mathml_scripts(graph, base, sub, sup, false)
    elseif haskey(MATH_DECORATIONS, label)
        body, sub, sup = parts
        text, element = MATH_LABELS[label]
        mark = "<$element data-symbol=\"$id\">$(mathml_escape(text))</$element>"
        base = label == "\\underline" ?
            "<munder accentunder=\"true\">$(argument(body))$mark</munder>" :
            "<mover accent=\"true\">$(argument(body))$mark</mover>"
        return mathml_scripts(graph, base, sub, sup, false)
    end
    text, element = MATH_LABELS[label]
    base = "<$element data-symbol=\"$id\">$(mathml_escape(text))</$element>"
    return mathml_scripts(graph, base, parts..., label in MATH_LIMITS)
end

function mathml_scripts(graph, base, sub, sup, limits)
    one_sub, one_sup, both = limits ? ("munder", "mover", "munderover") : ("msub", "msup", "msubsup")
    sub == 0 && sup == 0 && return base
    sup == 0 && return "<$one_sub>$base$(mathml_argument(graph, sub))</$one_sub>"
    sub == 0 && return "<$one_sup>$base$(mathml_argument(graph, sup))</$one_sup>"
    return "<$both>$base$(mathml_argument(graph, sub))$(mathml_argument(graph, sup))</$both>"
end

# Validation.

math_score(x) = 0 <= x <= 1 || mathfail("scores must be in [0, 1]")

function check_disjoint(ranges)
    sorted = sort(ranges; by = p -> (p[2].stroke, p[2].start))
    for (k, (owner, range)) in enumerate(sorted)
        for (other, next) in sorted[(k + 1):end]
            (next.stroke != range.stroke || next.start >= range.stop) && break
            other != owner && mathfail("a point belongs to two symbols, or to a symbol and unassigned")
        end
    end
end

function check_candidate(c::MathCandidate, vocabulary = MATH_VOCABULARY)
    math_score(c.score)
    owned = Tuple{Int,InkRange}[]
    for (k, s) in enumerate(c.symbols)
        math_score(s.score)
        math_label_in(s.label, vocabulary) || mathfail("label not in the vocabulary")
        !isempty(s.ink) && all(r -> r.start < r.stop, s.ink) ||
            mathfail("expected one or more non-empty ink ranges")
        append!(owned, (k, r) for r in s.ink)
        previous = s.score
        for (j, a) in enumerate(s.alternatives)
            math_score(a.score)
            a.score <= previous || mathfail("alternatives must not increase or exceed their symbol's score")
            previous = a.score
            math_label_in(a.label, vocabulary) || mathfail("label not in the vocabulary")
            (a.label == s.label || any(b -> b.label == a.label, s.alternatives[1:(j - 1)])) &&
                mathfail("repeated alternative label")
        end
    end
    all(r -> r.start < r.stop, c.unassigned) || mathfail("empty unassigned range")
    append!(owned, (0, r) for r in c.unassigned)
    check_disjoint(owned)
    graph = math_graph([s.label for s in c.symbols], c.relations; vocabulary)
    math_latex(graph) == c.latex || mathfail("latex differs from the canonical LaTeX of the graph")
    math_mathml(graph) == c.mathml || mathfail("mathml differs from the MathML of the graph")
end

"""Check a snapshot without the input ink."""
function validate_math_result(result::MathRecognition)
    result.version == MATH_RESULT_VERSION || mathfail("unsupported maths result version")
    any(v -> first(v) == result.vocabulary, MATH_VOCABULARIES) || mathfail("unknown maths vocabulary")
    all(s -> !isempty(strip(s)), (result.model.id, result.model.version)) ||
        mathfail("missing model id or version")
    previous = 1.0
    for c in result.candidates
        c.score <= previous || mathfail("candidate scores must not increase")
        previous = c.score
        check_candidate(c, result.vocabulary)
    end
    return result
end

function check_math_lengths(result::MathRecognition, stroke_lengths)
    for c in result.candidates
        ranges = [r for s in c.symbols for r in s.ink]
        append!(ranges, c.unassigned)
        for r in ranges
            r.stroke < length(stroke_lengths) && r.stop <= stroke_lengths[Int(r.stroke) + 1] ||
                mathfail("ink range outside input")
        end
        result.partial && continue
        covered = zeros(Int, length(stroke_lengths))
        reach = zeros(UInt32, length(stroke_lengths))
        for r in sort(ranges; by = r -> (r.stroke, r.start))
            k = Int(r.stroke) + 1
            first = max(r.start, reach[k])
            if r.stop > first
                covered[k] += r.stop - first
                reach[k] = r.stop
            end
        end
        covered == stroke_lengths || mathfail("a final result must account for every input point")
    end
end

"""Also check ranges against the point count of each input stroke, in order."""
function validate_math_result(result::MathRecognition, stroke_lengths)
    validate_math_result(result)
    check_math_lengths(result, collect(Int, stroke_lengths))
    return result
end

function check_truth(truth::MathTruth, strokes, lengths)
    owner = falses(strokes)
    for s in truth.symbols
        isempty(s.ink) && mathfail("expected one or more ink ranges")
        for r in s.ink
            r.stroke < strokes || mathfail("ink range outside input")
            owner[r.stroke + 1] && mathfail("a reference stroke belongs to two symbols")
            owner[r.stroke + 1] = true
            whole = isnothing(lengths) ? r.stop > 0 : r.stop == lengths[r.stroke + 1]
            r.start == 0 && whole || mathfail("reference symbols own whole strokes")
        end
    end
    all(owner) || mathfail("every region stroke belongs to a reference symbol")
    graph = math_graph([s.label for s in truth.symbols], truth.relations)
    math_latex(graph) == truth.latex || mathfail("latex differs from the canonical LaTeX of the graph")
end

"""Check an annotation, and with `trace_lengths`, against the document's traces."""
function validate_math_annotation(annotation::MathAnnotation, trace_lengths = nothing)
    annotation.version == MATH_ANNOTATION_VERSION || mathfail("unsupported maths annotation version")
    used = Set{UInt32}()
    for region in annotation.regions
        isempty(region.strokes) && mathfail("a maths region needs at least one stroke")
        for s in region.strokes
            s in used && mathfail("regions repeat or share a stroke")
            push!(used, s)
        end
        lengths = if isnothing(trace_lengths)
            nothing
        else
            all(s -> s < length(trace_lengths), region.strokes) || mathfail("ink range outside input")
            [Int(trace_lengths[s + 1]) for s in region.strokes]
        end
        isnothing(region.truth) || check_truth(region.truth, length(region.strokes), lengths)
        result = region.result
        isnothing(result) && continue
        result.partial && mathfail("an annotation stores final results only")
        validate_math_result(result)
        n = length(region.strokes)
        any(r.stroke >= n for c in result.candidates for r in [[r for s in c.symbols for r in s.ink]; c.unassigned]) &&
            mathfail("ink range outside input")
        isnothing(lengths) || check_math_lengths(result, lengths)
    end
    return annotation
end

# JSON.

function math_number(x)
    x isa Real && !(x isa Bool) || mathfail("expected a number")
    return Float64(x)
end

function parse_ink_ranges(a)
    map(result_array(a)) do r
        result_fields(r, "stroke", "start", "end")
        InkRange(result_index(r["stroke"]), result_index(r["start"]), result_index(r["end"]))
    end
end

function parse_math_relations(a)
    map(result_array(a)) do r
        result_fields(r, "parent", "child", "relation")
        MathRelation(result_index(r["parent"]), result_index(r["child"]), result_string(r["relation"]))
    end
end

function parse_math_object(o)
    result_fields(o, "kind", "version", "vocabulary", "partial", "model", "candidates")
    o["kind"] == "math" || mathfail("expected kind math")
    o["partial"] isa Bool || mathfail("expected boolean partial")
    model = o["model"]
    result_fields(model, "id", "version")
    candidates = map(result_array(o["candidates"])) do c
        result_fields(c, "score", "symbols", "relations", "latex", "mathml", "unassigned")
        symbols = map(result_array(c["symbols"])) do s
            result_fields(s, "label", "score", "ink", "alternatives")
            alternatives = map(result_array(s["alternatives"])) do a
                result_fields(a, "label", "score")
                MathAlternative(result_string(a["label"]), math_number(a["score"]))
            end
            MathSymbol(result_string(s["label"]), math_number(s["score"]), parse_ink_ranges(s["ink"]),
                       alternatives)
        end
        MathCandidate(math_number(c["score"]), symbols, parse_math_relations(c["relations"]),
                      result_string(c["latex"]), result_string(c["mathml"]),
                      parse_ink_ranges(c["unassigned"]))
    end
    return validate_math_result(MathRecognition(result_index(o["version"]), result_string(o["vocabulary"]),
        o["partial"], Model(result_string(model["id"]), result_string(model["version"])), candidates))
end

"""Read and validate a maths result snapshot."""
parse_math_result(json::AbstractString) = parse_math_object(JSON.parse(json; dicttype = ResultObject))

"""Read and validate the JSON of an inkcommons-math annotation."""
function parse_math_annotation(json::AbstractString)
    o = JSON.parse(json; dicttype = ResultObject)
    result_fields(o, "version", "regions")
    regions = map(result_array(o["regions"])) do r
        result_fields(r, "strokes", "truth", "result")
        truth = r["truth"]
        if !isnothing(truth)
            result_fields(truth, "symbols", "relations", "latex")
            symbols = map(result_array(truth["symbols"])) do s
                result_fields(s, "label", "ink")
                MathTruthSymbol(result_string(s["label"]), parse_ink_ranges(s["ink"]))
            end
            truth = MathTruth(symbols, parse_math_relations(truth["relations"]), result_string(truth["latex"]))
        end
        result = isnothing(r["result"]) ? nothing : parse_math_object(r["result"])
        MathRegion(UInt32[result_index(s) for s in result_array(r["strokes"])], truth, result)
    end
    return validate_math_annotation(MathAnnotation(result_index(o["version"]), regions))
end

json_ranges(ranges) = [(; r.stroke, r.start, var"end" = r.stop) for r in ranges]
json_relations(relations) = [(; r.parent, r.child, r.relation) for r in relations]

function math_result_object(result::MathRecognition)
    symbol(s) = (; s.label, s.score, ink = json_ranges(s.ink),
                 alternatives = [(; a.label, a.score) for a in s.alternatives])
    candidate(c) = (; c.score, symbols = symbol.(c.symbols), relations = json_relations(c.relations),
                    c.latex, c.mathml, unassigned = json_ranges(c.unassigned))
    return (; kind = "math", result.version, result.vocabulary, result.partial, result.model,
            candidates = candidate.(result.candidates))
end

"""Validate and encode a maths result snapshot."""
math_result_json(result::MathRecognition) = JSON.json(math_result_object(validate_math_result(result)))

"""Validate and encode an inkcommons-math annotation."""
function math_annotation_json(annotation::MathAnnotation)
    validate_math_annotation(annotation)
    truth(t) = isnothing(t) ? nothing :
        (; symbols = [(; s.label, ink = json_ranges(s.ink)) for s in t.symbols],
         relations = json_relations(t.relations), t.latex)
    regions = [(; r.strokes, truth = truth(r.truth),
                result = isnothing(r.result) ? nothing : math_result_object(r.result))
               for r in annotation.regions]
    return JSON.json((; annotation.version, regions))
end
