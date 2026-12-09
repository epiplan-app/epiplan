# kotlinx.serialization: keep generated serializers of the shared model
-keepclassmembers class io.github.luckythecookie.epiplan.wear.** { *** Companion; }
-keepclasseswithmembers class io.github.luckythecookie.epiplan.wear.** { kotlinx.serialization.KSerializer serializer(...); }
-dontwarn javax.annotation.**
