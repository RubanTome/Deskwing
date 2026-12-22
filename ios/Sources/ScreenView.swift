import AVFoundation
import UIKit

/// Shows the PC screen and reports the fingers placed on it.
final class ScreenView: UIView {
    var onTouches: (([TouchPoint]) -> Void)?
    var onKeyframeNeeded: (() -> Void)?

    private var videoSize = CGSize.zero
    private var builder = H264SampleBuilder()
    private var waitingForKeyframe = true
    /// Fingers being tracked, with the identifier the PC knows them by.
    private var fingers: [UITouch: UInt8] = [:]

    override class var layerClass: AnyClass { AVSampleBufferDisplayLayer.self }
    private var videoLayer: AVSampleBufferDisplayLayer { layer as! AVSampleBufferDisplayLayer }

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .black
        isMultipleTouchEnabled = true
        videoLayer.videoGravity = .resizeAspect
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("not used")
    }

    func begin(_ config: StreamConfig) {
        end()
        videoSize = CGSize(width: Int(config.width), height: Int(config.height))
    }

    func end() {
        videoSize = .zero
        builder = H264SampleBuilder()
        waitingForKeyframe = true
        fingers.removeAll()
        videoLayer.flushAndRemoveImage()
    }

    func show(_ frame: VideoFrame) {
        if videoLayer.status == .failed || videoLayer.requiresFlushToResumeDecoding {
            videoLayer.flush()
            // The frame at hand may itself be the keyframe that is needed.
            if !frame.isKeyframe {
                requestKeyframe()
            }
        }
        if frame.isKeyframe {
            waitingForKeyframe = false
        }
        guard !waitingForKeyframe else { return }
        do {
            videoLayer.enqueue(try builder.sampleBuffer(from: frame.data))
        } catch {
            requestKeyframe()
        }
    }

    private func requestKeyframe() {
        waitingForKeyframe = true
        onKeyframeNeeded?()
    }

    // MARK: Touches

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        let area = videoArea
        for touch in touches where area.contains(touch.location(in: self)) {
            guard let id = (UInt8(0)..<10).first(where: { !fingers.values.contains($0) }) else {
                break
            }
            fingers[touch] = id
        }
        report(touches, as: .down)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        report(touches, as: .move)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        report(touches, as: .up)
        touches.forEach { fingers[$0] = nil }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        report(touches, as: .cancel)
        touches.forEach { fingers[$0] = nil }
    }

    private func report(_ touches: Set<UITouch>, as phase: TouchPoint.Phase) {
        let area = videoArea
        let points = touches.compactMap { touch in
            fingers[touch].map { id in
                let position = Self.normalize(touch.location(in: self), in: area)
                return TouchPoint(id: id, phase: phase, x: position.x, y: position.y)
            }
        }
        if !points.isEmpty {
            onTouches?(points)
        }
    }

    /// Part of the view covered by the picture, black bars excluded.
    private var videoArea: CGRect {
        guard videoSize != .zero else { return .zero }
        return AVMakeRect(aspectRatio: videoSize, insideRect: bounds)
    }

    static func normalize(_ point: CGPoint, in area: CGRect) -> (x: UInt16, y: UInt16) {
        func scale(_ value: CGFloat, _ length: CGFloat) -> UInt16 {
            guard length > 0 else { return 0 }
            return UInt16((min(max(value / length, 0), 1) * CGFloat(UInt16.max)).rounded())
        }
        return (
            scale(point.x - area.minX, area.width),
            scale(point.y - area.minY, area.height)
        )
    }
}
