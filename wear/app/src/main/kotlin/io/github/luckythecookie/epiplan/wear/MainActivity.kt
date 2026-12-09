package io.github.luckythecookie.epiplan.wear

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.LaunchedEffect
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleResumeEffect

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        PlanStore.reload(this)
        setContent {
            LaunchedEffect(Unit) { PlanStore.pullFromDataLayer(applicationContext) }
            LifecycleResumeEffect(Unit) {
                PlanStore.reload(applicationContext)
                onPauseOrDispose { }
            }
            EpiplanWearApp()
        }
    }
}
