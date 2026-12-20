import SwiftUI

enum PortraitState: Equatable {
  case idle, inspect, design, check, reply, paused

  var weights: SIMD4<Float> {
    switch self {
    case .idle: .zero
    case .inspect: .init(1, 0, 0, 0)
    case .design: .init(0, 1, 0, 0)
    case .check: .init(0, 0, 1, 0)
    case .reply: .init(0, 0, 0, 1)
    case .paused: .init(0, 0, 0, -1)
    }
  }

  static func action(tool: String, phase: String) -> (Self, String) {
    switch tool.split(separator: ".").last {
    case "inspect_canvas": return (.inspect, "Inspecting layers…")
    case "preview_artwork": return (.inspect, "Reviewing artwork…")
    case "inspect_vector": return (.inspect, "Reading path points…")
    case "edit_vector": return (.design, "Editing vector points…")
    case "check_design": return (.check, "Checking brand rules…")
    case "change_avatar": return (.design, "Changing appearance…")
    case "edit_layers": return (.design, "Editing layers…")
    case "switch_logo": return (.design, "Switching logo variants…")
    case "add_rule": return (.check, "Adding a brand rule…")
    case "ignore_here", "restore_check": return (.check, "Updating rule exceptions…")
    case "write_guide": return (.design, "Updating the design guide…")
    case "train_style": return (.check, "Testing a fresh design…")
    default: break
    }
    switch phase {
    case "trainer": return (.inspect, "Reviewing your guide…")
    case "trial": return (.check, "Testing a fresh design…")
    default: return (.design, "Designing…")
    }
  }
}

extension SIMD4 where Scalar == Float {
  fileprivate var argument: Shader.Argument { .float4(x, y, z, w) }
}

struct AgentPortrait: View {
  let seed: Int
  let side: CGFloat
  var state: PortraitState = .idle
  var animated = false
  var gaze: CGPoint = .zero
  @Environment(\.accessibilityReduceMotion) private var reduceMotion
  @Environment(\.scenePhase) private var scenePhase
  @Environment(\.displayScale) private var scale

  private static let palette = [
    0x33DAB1, 0xFFAB48, 0x9789FF, 0xFF6F99, 0x50B7FF, 0xC4DA39, 0xDD7AF8, 0xFF7753,
  ]
  private var traits: SIMD4<Float> {
    let color = Self.palette[seed & 7]
    return .init(
      Float(color >> 16) / 255, Float((color >> 8) & 255) / 255, Float(color & 255) / 255,
      Float(seed % 997) * 0.94)
  }

  var body: some View {
    let moving =
      !reduceMotion && scenePhase == .active && (animated || (state != .idle && state != .paused))
    TimelineView(.animation(minimumInterval: 1.0 / 30, paused: !moving)) { time in
      let seconds =
        moving
        ? Float(time.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600)) : 0
      let frame = SIMD4<Float>(
        seconds, Float(side * scale), moving ? Float(gaze.x) : 0, moving ? Float(gaze.y) : 0)
      Rectangle().fill(Color.white)
        .colorEffect(
          ShaderLibrary.renderAgent(
            traits.argument, frame.argument, state.weights.argument, .float(side)))
    }
    .frame(width: side, height: side)
    .allowsHitTesting(false)
    .accessibilityHidden(true)
  }
}

extension Studio {
  func mood(_ agent: Payload) -> PortraitState {
    guard let room else { return .idle }
    for i in agent["notes"].array.indices.reversed() {
      if let run = room.progress(agent.id, i), run.active {
        return room.streams[run.id]?.state ?? .inspect
      }
    }
    if let i = agent["notes"].array.indices.last,
      let last = room.progress(agent.id, i), ["failed", "conflict", "paused"].contains(last.status)
    {
      return .paused
    }
    return .idle
  }
}
