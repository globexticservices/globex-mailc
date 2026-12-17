// Chistes para el botón «Eugenviar»: chistes clásicos del repertorio de Eugenio (muchos son
// populares y él los hizo famosos), contados a su manera. Van dentro de la aplicación: funciona sin
// conexión. Solo chistes aptos para el correo de trabajo.
const EUGENIO_CHISTES = [
  'Saben aquel que diu que es un tío que se cae por un barranco y, de milagro, se agarra a una rama. Mira para arriba y grita: «¿Hay alguien ahí?». Y se oye una voz muy solemne: «Soy Dios. Suéltate, hijo mío, que yo te recogeré». El tío se lo piensa un poco y grita: «¿Hay alguien más?».',
  'Saben aquel que diu que va un señor al médico y le dice: «Doctor, doctor, ¿cómo tengo la vista?». Y el médico: «Pues… no sé, como siempre: en la cara».',
  'Saben aquel que diu que es un tío tan, tan despistado, que se fue a buscar las gafas… y las llevaba puestas. Las buscó durante dos horas. Y no las encontró, porque ya las llevaba.',
  'Saben aquel que diu que un señor entra en una tienda y pregunta: «¿Tienen ustedes zapatos de cocodrilo?». Y el dependiente: «Sí, señor. ¿Qué número calza el cocodrilo?».',
  'Saben aquel que diu que es un paracaidista novato. El instructor le dice: «Usted salta, cuenta hasta diez y tira de la anilla. Si no se abre, tira de la de reserva. Y abajo le espera una furgoneta que le trae de vuelta». El tío salta, tira de la anilla: nada. Tira de la de reserva: nada. Y mientras cae dice: «Ya verás como la furgoneta tampoco está».',
  'Saben aquel que diu que llama un señor a la puerta del vecino: «Perdone, ¿tiene usted un martillo?». «Sí». «¿Me lo deja?». «No». Y el primero: «¡Pues ya sabía yo que era usted un tacaño! Menos mal que tengo uno en casa».',
  'Saben aquel que diu que un tío va a la farmacia: «Deme algo para la tos». Le dan un laxante. «Oiga, ¿esto es para la tos?». Y el farmacéutico: «Usted tómeselo, que ya verá cómo no se atreve a toser».',
  'Saben aquel que diu que es un señor que tiene un loro que habla siete idiomas. Va un amigo y le dice: «¡Pero qué maravilla! ¿Y qué dice?». Y el señor: «Nada, que es muy tímido».',
  'Saben aquel que diu que llega un tío a un hotel: «¿Cuánto cuesta la habitación?». «Cien euros el primer piso, ochenta el segundo, sesenta el tercero…». Y el tío se da la vuelta. «¿No le convence?». «No, es que el hotel es muy bajito para mí».',
  'Saben aquel que diu que un señor muy mayor va al médico. «Doctor, me duele la pierna derecha». «Es la edad». «Pues la izquierda tiene los mismos años y no me duele».',
  'Saben aquel que diu que un tío está pescando y pasa otro: «¿Pican?». «No, pique usted si quiere, que es gratis».',
  'Saben aquel que diu que dos tíos se encuentran: «¿Cómo te va?». «Pues ahora trabajo en una fábrica de relojes». «¿Y qué haces?». «Las horas extra».',
  'Saben aquel que diu que es un señor que va al psiquiatra: «Doctor, todo el mundo me ignora». Y el psiquiatra: «¡Siguiente!».',
  'Saben aquel que diu que un jefe le pregunta al empleado nuevo: «¿Usted cree en la vida después de la muerte?». «Sí, señor». «Pues ya me lo explico: ayer pidió el día libre para ir al entierro de su abuela, y su abuela ha venido esta tarde a buscarle».',
  'Saben aquel que diu que un tío entra en un bar con una jirafa. La jirafa se toma diez cervezas y se cae redonda al suelo. El tío paga lo suyo y se va. Y el camarero: «¡Eh, oiga! ¡Que se deja eso ahí tirado!». Y el tío: «Eso no es un “eso”, es una jirafa».',
  'Saben aquel que diu que un señor llama a la puerta y abre un niño con un puro en la boca y un whisky en la mano. El señor le pregunta: «Niño, ¿está tu padre en casa?». Y el niño: «¿Usted qué cree?».',
  'Saben aquel que diu que es un tío tan bajito, tan bajito, que cuando llovía era el último en enterarse.',
  'Saben aquel que diu que es un tío tan tacaño, tan tacaño, que cuando le preguntaban la hora, contestaba: «¿Y usted qué me da?».',
  'Saben aquel que diu que un tío le dice a otro: «Me he comprado un perro sin patas». «¿Y cómo se llama?». «No hace falta llamarle: no viene».',
  'Saben aquel que diu que va un caracol por la carretera y le atropella una tortuga. Llega la policía y le pregunta: «¿Cómo ha sido?». Y el caracol: «No sé, todo ha ido tan rápido…».',
  'Saben aquel que diu que un señor está en el restaurante: «¡Camarero! Hay una mosca en mi sopa». Y el camarero: «No grite, que todos van a querer una».',
  'Saben aquel que diu que un tío llega tarde al trabajo y el jefe le dice: «¡Usted tenía que estar aquí a las ocho!». Y el tío: «¿Por qué? ¿Qué pasó a las ocho?».',
  'Saben aquel que diu que dos amigos van por el desierto. Uno lleva una puerta de coche a cuestas. El otro le pregunta: «¿Para qué llevas eso?». «Hombre, por si hace calor, bajo la ventanilla».',
  'Saben aquel que diu que un señor va al oculista: «Doctor, veo manchas negras». «¿Ha visto usted al oftalmólogo?». «No, solo manchas negras».',
  'Saben aquel que diu que es un tío que va a una entrevista de trabajo. «¿Cuál es su mayor defecto?». «La sinceridad». «Hombre, eso no es un defecto». «Mire, lo que usted opine me importa un pimiento».',
  'Saben aquel que diu que un señor le dice a su vecino: «Esta noche he soñado que me tocaba la lotería». «¿Y qué número era?». «No me acuerdo, pero me lo gasté todo».',
  'Saben aquel que diu que un tío llama al fontanero: «Venga rápido, que se me inunda la casa». «¿Y ha cerrado la llave de paso?». «No, pero he puesto a los niños a achicar con un cubo y ya nadan muy bien».',
  'Saben aquel que diu que es un tío que se compra un boomerang nuevo. Y se pasó toda la tarde intentando tirar el viejo.',
  'Saben aquel que diu que un señor le dice al médico: «Doctor, me he tragado una moneda de dos euros». «¿Y cuándo fue?». «Hace un mes». «¿Y por qué no ha venido antes?». «Porque hasta ahora no me hacía falta el dinero».',
  'Saben aquel que diu que es un tío que llega a una ferretería: «¿Tienen tornillos?». «Sí». «¿Y tuercas?». «También». «Pues entonces, ¿por qué no lo arreglan?».',
  'Saben aquel que diu que un tío le pregunta a otro: «¿Tú qué opinas de la ignorancia y de la indiferencia?». Y el otro: «Ni lo sé, ni me importa».',
  'Saben aquel que diu que un niño le pregunta a su padre: «Papá, ¿qué se siente al tener un hijo tan guapo?». Y el padre: «No sé, hijo, pregúntale a tu abuelo».',
  'Saben aquel que diu que un tío entra en una oficina y pregunta: «¿Es aquí donde se necesita un hombre responsable?». «Sí». «Pues vengo a por el puesto». «Muy bien. ¿Y por qué cree que es usted responsable?». «Porque en mi último trabajo, cada vez que algo salía mal, decían que el responsable era yo».',
  'Saben aquel que diu que un señor le dice a otro: «Yo, por la mañana, me tomo un café y no puedo dormir». «Pues yo me lo tomo por la noche y me duermo enseguida». «¿Ah, sí?». «Sí, pero es que yo me lo tomo en la cama».',
  'Saben aquel que diu que es un tío tan ordenado, tan ordenado, que cuando le tocó la lotería, devolvió el décimo porque no le cabía en el cajón de los recibos.',
  'Saben aquel que diu que un tío va al banco: «Quiero abrir una cuenta conjunta». «¿Con su mujer?». «No, con alguien que tenga dinero».',
  'Saben aquel que diu que un señor le pregunta a un guardia: «¿Para ir al hospital?». Y el guardia: «Usted cruce con el semáforo en rojo, que enseguida llega».',
  'Saben aquel que diu que es un tío que se encuentra una lámpara, la frota y sale un genio: «Te concedo un deseo». «Quiero que mi suegra viva en Australia». «Eso es muy difícil; pide otra cosa». «Pues quiero entender a mi jefe». Y el genio: «A ver, enséñame el mapa de Australia».',
  'Saben aquel que diu que va un tío por la calle y se encuentra a un amigo: «¡Hombre, cuánto tiempo! ¿Sigues trabajando en lo mismo?». «No, ahora estoy en paro». «¿Y qué tal?». «Pues mira, no me puedo quejar: tengo todo el día ocupado buscando trabajo».',
  'Saben aquel que diu que un tío le dice al médico: «Doctor, tengo tendencia a olvidarlo todo». «¿Y desde cuándo le pasa?». «¿Desde cuándo me pasa el qué?».',
];

/** Un chiste al azar (sin repetir el último de esta ventana). */
function eugenioChiste() {
  let i;
  do i = Math.floor(Math.random() * EUGENIO_CHISTES.length);
  while (EUGENIO_CHISTES.length > 1 && i === eugenioChiste.last);
  eugenioChiste.last = i;
  return EUGENIO_CHISTES[i];
}
