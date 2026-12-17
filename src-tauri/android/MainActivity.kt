// Actividad principal de Globex MailC en Android. La CI la copia sobre la que genera
// `cargo tauri android init` (gen/android no se guarda en el repositorio).
//
// Desde Android 15 la app ocupa toda la pantalla, también bajo la barra de estado (hora, batería),
// la barra de navegación y la cámara, y el visor web no recibe esos márgenes. Aquí se aplican como
// relleno de la vista, junto con el del teclado, para que nada quede tapado.
package es.globex.mailc

import android.os.Bundle
import android.view.View
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    val root = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }
}
