import Cocoa
import InputMethodKit

let app = NSApplication.shared
let delegate = PinyinIMEAppDelegate()
app.delegate = delegate
app.run()
