import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private let screen = ScreenViewController()

    func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options connectionOptions: UIScene.ConnectionOptions
    ) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = screen
        window.makeKeyAndVisible()
        self.window = window
    }

    // iPadOS closes the sockets of suspended apps, so the server follows the
    // app in and out of the foreground.
    func sceneWillEnterForeground(_ scene: UIScene) {
        screen.start()
    }

    func sceneDidEnterBackground(_ scene: UIScene) {
        screen.stop()
    }
}
