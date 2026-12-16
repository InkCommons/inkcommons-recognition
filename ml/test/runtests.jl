using InkCommonsML
using Test

@testset "CTC greedy decoding" begin
    alphabet = ['_', 'é', 't']
    # Frames: é é _ t t _ é  →  "été"
    best = [2, 2, 1, 3, 3, 1, 2]
    scores = zeros(3, length(best))
    for (frame, class) in enumerate(best)
        scores[class, frame] = 1.0
    end
    @test ctc_greedy_decode(scores, alphabet) == "été"
    @test ctc_greedy_decode(zeros(3, 0), alphabet) == ""
    @test_throws DimensionMismatch ctc_greedy_decode(zeros(2, 1), alphabet)
end

@testset "Recognition result v1" begin
    span = InkCommonsML.Span(InkCommonsML.character, (start = 3, stop = 4), [InkCommonsML.InkRange(1, 0, 5)])
    candidate = InkCommonsML.Candidate("hi 𝓐", 0.75, [span])
    model = InkCommonsML.Model("example/cursive", "1.2.0")
    result = InkCommonsML.Recognition(InkCommonsML.RESULT_VERSION, true, "en", model, [candidate])
    @test result.version == 1
    chars = only(only(result.candidates).spans).chars
    @test collect(candidate.text)[(chars.start + 1):chars.stop] == ['𝓐']
end

@testset "InkML annotation profile v1" begin
    span = InkCommonsML.Span(InkCommonsML.character, (start = 0, stop = 1), [InkCommonsML.InkRange(1, 0, 1)])
    payload = InkCommonsML.InkMLPayload(InkCommonsML.INKML_PROFILE_VERSION, [nothing, "dot"], [span], nothing)
    profile = InkCommonsML.InkMLProfile("i", "synthetic", nothing, typemax(UInt64), "fr", payload)
    @test profile.payload.version == 1
    @test isnothing(profile.payload.recognition)
    stroke = only(only(payload.truth_spans).ink).stroke
    @test profile.payload.trace_ids[stroke + 1] == "dot"
end
