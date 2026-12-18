package dev.rprobedesk

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.isPrimaryPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.*
import dev.rprobedesk.resources.*
import org.jetbrains.compose.resources.Font

@Immutable
internal class DeskPalette(
    val background:Color, val sidebar:Color, val surface:Color, val raised:Color, val border:Color,
    val ink:Color, val muted:Color, val accent:Color, val primary:Color, val onAccent:Color, val selection:Color, val selectionBorder:Color,
    val paleGreen:Color, val green:Color, val paleRed:Color, val error:Color,
    val paleBlue:Color, val blue:Color, val warning:Color,
)

internal val LightDeskPalette=DeskPalette(
    background=Color(0xfff8f8f9), sidebar=Color(0xfff2f2f4), surface=Color(0xfffefefe), raised=Color(0xfff3f3f5), border=Color(0xffe1e0e5),
    ink=Color(0xff403d47), muted=Color(0xff686571), accent=Color(0xff6043b8), primary=Color(0xff6548b3), onAccent=Color(0xfffaf8ff),
    selection=Color(0xfff0ebfc), selectionBorder=Color(0xffa490d9),
    paleGreen=Color(0xffe2f3ed), green=Color(0xff176b50), paleRed=Color(0xffffe8ea), error=Color(0xffac2937),
    paleBlue=Color(0xffe7f1fc), blue=Color(0xff2762a0), warning=Color(0xff895a10),
)
internal val DarkDeskPalette=DeskPalette(
    background=Color(0xff1b1b1d), sidebar=Color(0xff161617), surface=Color(0xff232325), raised=Color(0xff2c2c2f), border=Color(0xff3a393f),
    ink=Color(0xffd9d6e0), muted=Color(0xffb2afb8), accent=Color(0xffc9b2fb), primary=Color(0xff7050b1), onAccent=Color(0xfffaf8ff),
    selection=Color(0xff392f48), selectionBorder=Color(0xff6c587d),
    paleGreen=Color(0xff203b31), green=Color(0xff65d9ae), paleRed=Color(0xff44292c), error=Color(0xffff8a88),
    paleBlue=Color(0xff233646), blue=Color(0xff8dc7ef), warning=Color(0xffe5bc7a),
)
private val LocalDeskPalette=staticCompositionLocalOf { LightDeskPalette }
internal val DeskBackground:Color @Composable get()=LocalDeskPalette.current.background
internal val DeskSidebar:Color @Composable get()=LocalDeskPalette.current.sidebar
internal val DeskSurface:Color @Composable get()=LocalDeskPalette.current.surface
internal val DeskRaised:Color @Composable get()=LocalDeskPalette.current.raised
internal val DeskBorder:Color @Composable get()=LocalDeskPalette.current.border
internal val DeskInk:Color @Composable get()=LocalDeskPalette.current.ink
internal val DeskMuted:Color @Composable get()=LocalDeskPalette.current.muted
internal val DeskAccent:Color @Composable get()=LocalDeskPalette.current.accent
internal val DeskSelection:Color @Composable get()=LocalDeskPalette.current.selection
internal val DeskSelectionBorder:Color @Composable get()=LocalDeskPalette.current.selectionBorder
internal val DeskPaleGreen:Color @Composable get()=LocalDeskPalette.current.paleGreen
internal val DeskGreen:Color @Composable get()=LocalDeskPalette.current.green
internal val DeskPaleRed:Color @Composable get()=LocalDeskPalette.current.paleRed
internal val DeskError:Color @Composable get()=LocalDeskPalette.current.error
internal val DeskPaleBlue:Color @Composable get()=LocalDeskPalette.current.paleBlue
internal val DeskBlue:Color @Composable get()=LocalDeskPalette.current.blue
internal val DeskWarning:Color @Composable get()=LocalDeskPalette.current.warning
internal val DeskShape = RoundedCornerShape(8.dp)
internal val CompactDesk = staticCompositionLocalOf { false }
internal val TouchControls = staticCompositionLocalOf { false }
internal val LocalReducedMotion = compositionLocalOf { true }
private val Mono = staticCompositionLocalOf<FontFamily> { FontFamily.Monospace }
internal val DeskMono: FontFamily @Composable get() = Mono.current

@Composable
internal fun DeskTheme(reducedMotion:Boolean,dark:Boolean,touch:Boolean=false,content: @Composable () -> Unit) {
    val numeric = Font(Res.font.jetbrains_mono)
    val p=if(dark) DarkDeskPalette else LightDeskPalette
    val colors = Colors(primary=p.primary,primaryVariant=p.primary,secondary=p.accent,secondaryVariant=p.accent,
        background=p.background,surface=p.surface,error=p.error,onPrimary=p.onAccent,onSecondary=if(dark) p.background else p.onAccent,
        onBackground=p.ink,onSurface=p.ink,onError=p.surface,isLight=!dark)
    val typography = Typography(defaultFontFamily=FontFamily.SansSerif,
        h6=TextStyle(fontSize=22.sp,lineHeight=29.sp,letterSpacing=(-.2).sp,fontWeight=FontWeight.Medium),
        subtitle1=TextStyle(fontSize=15.sp,lineHeight=20.sp,fontWeight=FontWeight.Medium),
        body1=TextStyle(fontSize=14.sp,lineHeight=20.sp), body2=TextStyle(fontSize=13.sp,lineHeight=18.sp),
        button=TextStyle(fontSize=13.sp,lineHeight=17.sp,fontWeight=FontWeight.Medium))
    BoxWithConstraints(Modifier.fillMaxSize()) {
        CompositionLocalProvider(LocalDeskPalette provides p,LocalReducedMotion provides reducedMotion,Mono provides remember(numeric){FontFamily(numeric)},
            TouchControls provides touch, CompactDesk provides (maxWidth<760.dp || maxHeight<450.dp)) {
            MaterialTheme(colors=colors,typography=typography,shapes=Shapes(DeskShape,DeskShape,DeskShape),content=content)
        }
    }
}

@Composable
internal fun Modifier.deskReveal():Modifier {
    val reduced=LocalReducedMotion.current
    val progress=remember { Animatable(if(reduced) 1f else 0f) }
    LaunchedEffect(reduced) {
        if(reduced) progress.snapTo(1f)
        else progress.animateTo(1f,tween(160,easing=LinearOutSlowInEasing))
    }
    return graphicsLayer {
        val remaining=if(reduced) 0f else 1f-progress.value
        alpha=1f-.30f*remaining
        translationY=5.dp.toPx()*remaining
    }
}

@Composable
internal fun DeskTitle(text:String) {
    // The Latin heading's ink is centered 1.5 sp below the CJK headings on the shared baseline.
    val offset=if(text=="Shell") Modifier.offset { IntOffset(0,(-1.5).sp.roundToPx()) } else Modifier
    Text(tr(text),offset,style=MaterialTheme.typography.h6,color=DeskAccent)
}

@Composable
internal fun DeskButton(label:String,enabled:Boolean=true,modifier:Modifier=Modifier,tint:Color=DeskSurface,
                        selected:Boolean?=null,localize:Boolean=true,click:()->Unit) {
    val interactions=remember { MutableInteractionSource() }
    val focused by interactions.collectIsFocusedAsState()
    val hovered by interactions.collectIsHoveredAsState()
    val interactionPressed by interactions.collectIsPressedAsState()
    var pointerDown by remember { mutableStateOf(false) }
    val pressed=enabled && (pointerDown || interactionPressed)
    val ink=when(tint) {
        DeskPaleGreen -> DeskGreen
        DeskPaleRed -> DeskError
        DeskPaleBlue -> DeskBlue
        DeskSurface -> DeskMuted
        else -> DeskAccent
    }
    val primary=tint==DeskAccent
    val base=when { primary -> MaterialTheme.colors.primary; selected==false -> DeskSurface; else -> tint }
    val interactionInk=if(primary) MaterialTheme.colors.onPrimary else DeskInk
    val target=when {
        !enabled -> DeskRaised
        pressed -> lerp(base,interactionInk,.18f)
        hovered -> lerp(base,interactionInk,.06f)
        else -> base
    }
    val bg=if(LocalReducedMotion.current) target else {
        val immediate=pressed || !enabled
        val animated by animateColorAsState(target,animationSpec=if(immediate) snap()
            else tween(120,easing=LinearOutSlowInEasing))
        if(immediate) target else animated
    }
    val keyboardFocus=focused && LocalInputModeManager.current.inputMode==InputMode.Keyboard
    val stroke=when {
        keyboardFocus && primary -> DeskSelection
        keyboardFocus -> DeskAccent
        !enabled || tint==DeskSurface || (selected==false && !primary) -> DeskBorder
        primary -> base
        else -> lerp(base,ink,.28f)
    }
    val textColor=when {
        !enabled -> DeskMuted.copy(alpha=.65f)
        primary -> MaterialTheme.colors.onPrimary
        selected==false -> DeskMuted
        else -> ink
    }
    val state=if(selected==null) modifier else modifier.semantics { this.selected=selected }
    Box(state.heightIn(min=if(CompactDesk.current || TouchControls.current) 48.dp else 32.dp).clip(DeskShape)
        .background(bg).border(if(keyboardFocus) 2.dp else 1.dp,stroke,DeskShape)
        // Scroll containers may defer Clickable's press interaction. Observe contact for paint only.
        .pointerInput(enabled) {
            if(enabled) awaitEachGesture {
                val down=awaitFirstDown(requireUnconsumed=false,pass=PointerEventPass.Initial)
                if(down.type!=PointerType.Mouse || currentEvent.buttons.isPrimaryPressed) {
                    pointerDown=true
                    try { waitForUpOrCancellation(PointerEventPass.Main) } finally { pointerDown=false }
                }
            }
        }
        .clickable(enabled=enabled,role=Role.Button,interactionSource=interactions,indication=null,onClick=click)
        .padding(horizontal=11.dp,vertical=4.dp),contentAlignment=Alignment.Center) {
        Text(if(localize) tr(label) else label,Modifier.offset { IntOffset(0,(-1).sp.roundToPx()) },
            textAlign=androidx.compose.ui.text.style.TextAlign.Center,style=MaterialTheme.typography.button,
            fontWeight=if(primary) FontWeight.Medium else FontWeight.Normal,color=textColor)
    }
}

@Composable
internal fun PrimaryButton(label:String,enabled:Boolean=true,click:()->Unit) = DeskButton(label,enabled,tint=DeskAccent,click=click)

@Composable
internal fun DeskInput(value:String,label:String,change:(String)->Unit,modifier:Modifier=Modifier,enabled:Boolean=true,
                       keyboard:KeyboardOptions=KeyboardOptions.Default,visual:VisualTransformation=VisualTransformation.None,
                       monospace:Boolean=false,single:Boolean=true,maxLines:Int=if(single) 1 else 6,invalid:Boolean=false) {
    val source=remember { MutableInteractionSource() }
    val focusManager=LocalFocusManager.current
    val focused by source.collectIsFocusedAsState()
    val border=when { invalid->DeskError; focused->DeskAccent; else->DeskBorder }
    Column(modifier,verticalArrangement=Arrangement.spacedBy(4.dp)) {
        Text(tr(label),fontSize=13.sp,color=DeskMuted)
        BasicTextField(value,change,Modifier.fillMaxWidth().semantics { contentDescription=tr(label) }
            .onPreviewKeyEvent { event ->
                if (single || event.key != Key.Tab || event.isCtrlPressed || event.isAltPressed || event.isMetaPressed) false
                else {
                    if (event.type == KeyEventType.KeyDown) focusManager.moveFocus(if (event.isShiftPressed) FocusDirection.Previous else FocusDirection.Next)
                    true
                }
            },
            enabled=enabled,singleLine=single,maxLines=if(single) maxLines else Int.MAX_VALUE,interactionSource=source,
            keyboardOptions=keyboard,visualTransformation=visual,cursorBrush=SolidColor(DeskAccent),
            textStyle=MaterialTheme.typography.body1.copy(color=DeskInk,fontFamily=if(monospace) DeskMono else null),
            decorationBox={ inner -> Box(Modifier.fillMaxWidth().heightIn(min=if(!single) 64.dp else if(TouchControls.current) 48.dp else 36.dp)
                .background(if(enabled) DeskSurface else DeskRaised,DeskShape)
                .border(if(focused) 2.dp else 1.dp,border,DeskShape).padding(horizontal=9.dp,vertical=7.dp),
                contentAlignment=if(single) Alignment.CenterStart else Alignment.TopStart) {
                if(single) inner() else {
                    val limit=with(LocalDensity.current) { (MaterialTheme.typography.body1.lineHeight*maxLines).toDp() }
                    DeskScrollColumn(Modifier.fillMaxWidth().heightIn(max=limit)) { inner() }
                }
            } })
    }
}

@Composable
internal fun Modifier.deskPanel() = clip(DeskShape).background(DeskSurface).border(1.dp,DeskBorder,DeskShape)

@Composable
internal fun Modifier.initialKeyboardFocus(): Modifier {
    val requester=remember { FocusRequester() }
    val inputMode=LocalInputModeManager.current
    LaunchedEffect(Unit) { if (inputMode.inputMode == InputMode.Keyboard) requester.requestFocus() }
    return focusRequester(requester)
}
